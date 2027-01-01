//! Shared Bevy presenter. Standalone import for either Waldplanet entry.
//! Feed one camera-relative world snapshot before Present each Update.
//! No dependency on a terrain, player controller, save format or audio mixer.
#[path = "flames.rs"]
mod flames;
#[path = "library.rs"]
mod library;
#[path = "mist.rs"]
mod mist;
#[path = "molten.rs"]
mod molten;
#[path = "mount.rs"]
pub(super) mod mount;
#[path = "strokes.rs"]
pub mod strokes;
#[path = "volume.rs"]
mod volume;
pub(crate) use volume::melt_mesh;

use bevy::prelude::*;
use std::path::PathBuf;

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

#[derive(Resource)]
pub struct MeltBudget(pub usize);

// Ordered only for the immutable startup paint-detail ceiling. This is not a
// heat/contact budget: the legacy MeltBudget resource remains independent.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Quality {
    Off,
    Low,
    Medium,
    High,
}

#[derive(Resource, Clone, Copy)]
struct StartupQuality(Quality);

/// Live presentation detail for the native globe's existing graphics owner.
/// Neither Off nor the old contact-work budget is a selectable live detail.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaintDetail { Low, Medium, High }

/// Reuses the same single startup-created local/remote paint pool. The original
/// developer-selected ceiling, including Off, cannot be raised by an ordinary
/// graphics selection. Never touch MeltBudget, mount state, accepted strokes,
/// impact positions or the canonical heat/receipt owner here.
pub(crate) fn set_paint_detail(world:&mut World,detail:PaintDetail)->Option<PaintDetail>{
    let cap=world.get_resource::<StartupQuality>()?.0;
    let requested=match detail{
        PaintDetail::Low=>Quality::Low,PaintDetail::Medium=>Quality::Medium,PaintDetail::High=>Quality::High,
    };
    let applied=requested.min(cap);
    world.get_resource_mut::<Quality>()?.set_if_neq(applied);
    match applied{
        Quality::Off=>None,Quality::Low=>Some(PaintDetail::Low),
        Quality::Medium=>Some(PaintDetail::Medium),Quality::High=>Some(PaintDetail::High),
    }
}

#[derive(Resource)]
struct AssetDirectory(PathBuf);

#[derive(Resource, Default)]
pub(super) struct Frame {
    pub(super) id: &'static str,
    pub(super) eye: Transform,
    pub(super) end: Option<Vec3>,
    pub(super) equipped: bool,
    pub(super) reduced: bool,
    pub(super) active: bool,
    clearance: f32,
    pub(super) age: f32,
    pub(super) opacity: f32,
    width: Option<f32>,
    pub(super) splash: Option<(Vec3, Vec3, f32)>,
    pub(super) surface: Option<(Vec3, Vec3)>,
    pub(super) hot: bool,
    pub(super) flash: f32,
    // Native-only actual object receiver provenance. Retained release still
    // requires current proof; legacy standalone inputs leave this false.
    pub(super) object_receiver:bool,
    pub(super) late_pending:bool,
    previous: Aim,
}

/// Submit ToolView and any strokes::Extra before this set in Update.
#[derive(SystemSet, Debug, Eq, PartialEq, Clone, Copy, Hash)]
pub struct Present;

#[derive(SystemSet, Debug, Eq, PartialEq, Clone, Copy, Hash)]
pub(super) enum Stage {
    Animate,
    Mount,
    Paint,
}
/// Native confirmed configured Guest can defer only the existing paint draw
/// until its real object/camera visibility is published. Standalone and all
/// ordinary tool paths retain the Update draw, never both draws in one frame.
#[derive(Resource,Default)]
pub(super) struct LatePaint(pub(super) bool);
/// Ephemeral actual per-outlet permission for the EXISTING local direct
/// draw. Animate clears it before every frame, including a retained fade.
#[derive(Resource,Default)]
pub(super) struct ObjectPaintGate(pub(super) [Option<strokes::NativeObjectStrokePermit>;2]);
pub(super) fn native_object_draw_pending(world:&World)->bool{
    world.get_resource::<Frame>().is_some_and(|f|f.equipped&&(f.late_pending||f.object_receiver&&f.end.is_some()))
}
pub(super) fn native_object_strokes(world:&World)->[Option<strokes::NativeObjectStrokeRead>;2]{
    let (Some(f),Some(tips),Some(q))=(world.get_resource::<Frame>(),world.get_resource::<mount::Outlets>(),world.get_resource::<Quality>())else{return [None;2];};
    if !f.object_receiver{return [None;2];}
    std::array::from_fn(|i|tips.0[i].and_then(|tip|strokes::native_object_stroke(f,tip,i,*q)))
}
fn ordinary_paint(mode:Res<LatePaint>)->bool{!mode.0}
fn deferred_paint(mode:Res<LatePaint>)->bool{mode.0}
fn late_root_visibility(mut slots:Query<(&Visibility,&mut InheritedVisibility),(With<strokes::Slot>,Without<ChildOf>)>){
    // These are the fixed existing root-level paint slots, not the world's
    // model descendants. VisibilityPropagate already ran before the native
    // object/book scene proof, so mirror only these owned roots' exact result
    // before CheckVisibility; no second whole-world propagation.
    for (visibility,mut inherited) in &mut slots{
        inherited.set_if_neq(if *visibility==Visibility::Hidden{InheritedVisibility::HIDDEN}else{InheritedVisibility::VISIBLE});
    }
}
pub(super) fn install_late_paint(app:&mut App,set:impl SystemSet){
    if app.world().contains_resource::<strokes::Extra>(){
        app.add_systems(PostUpdate,(strokes::draw,late_root_visibility).chain().in_set(set).run_if(deferred_paint));
    }
}

/// Directory must match AssetPlugin's file_path. Off keeps the same hands,
/// view model and camera, skipping the procedural meshes and effect material.
pub struct ToolPresentation(pub PathBuf);

impl Plugin for ToolPresentation {
    fn build(&self, app: &mut App) {
        let quality = match std::env::var("FOREST_TOOL_VFX").as_deref() {
            Ok("off") => Quality::Off,
            Ok("low") => Quality::Low,
            Ok("medium") => Quality::Medium,
            Ok("high") | Err(_) => Quality::High,
            _ => panic!("FOREST_TOOL_VFX: expected off, low, medium or high"),
        };
        let reduced = std::env::var("FOREST_TOOL_REDUCED").as_deref() == Ok("1");
        let limit = match quality {
            _ if reduced => 3,
            Quality::Low => 3,
            Quality::Medium => 6,
            Quality::Off | Quality::High => 9,
        };
        app.insert_resource(MeltBudget(limit))
            .insert_resource(AssetDirectory(self.0.clone()))
            .insert_resource(quality)
            .insert_resource(StartupQuality(quality))
            .init_resource::<ToolView>()
            .init_resource::<LatePaint>()
            .init_resource::<ObjectPaintGate>()
            .insert_resource(Frame {
                reduced,
                ..default()
            })
            .configure_sets(
                Update,
                (Stage::Animate, Stage::Mount, Stage::Paint)
                    .chain()
                    .in_set(Present),
            )
            .add_systems(Startup, mount::setup)
            .add_systems(
                Update,
                (
                    animate.in_set(Stage::Animate),
                    mount::pose.in_set(Stage::Mount),
                ),
            );
        if quality != Quality::Off {
            app.init_resource::<strokes::Extra>()
                .add_plugins(MaterialPlugin::<library::Paint>::default())
                .add_systems(Startup, strokes::setup)
                .add_systems(Update, strokes::draw.in_set(Stage::Paint).run_if(ordinary_paint));
        }
    }
}

/// One local view for this frame, in the same render-origin space as the
/// camera. A missing submission (e.g. a disconnect) cancels stale effects.
#[derive(Resource, Default)]
pub struct ToolView(Option<Sample>, Option<(Vec3, Vec3)>, Option<bool>,bool,bool);

impl ToolView {
    pub fn submit(&mut self, sample: Sample) {
        self.1 = None;
        self.2 = None;
        self.3 = false;self.4=false;
        if !IDS.contains(&sample.id) {
            error!("E263 unknown tool ID {:?}", sample.id);
            self.0 = None;
            return;
        }
        self.0 = Some(sample);
    }

    /// Accepted local activation. Global callers can still use their own pulse clock.
    pub fn set_trigger(&mut self, trigger: bool) {
        self.2 = Some(trigger);
    }

    /// Only the actual native object-contact adapter sets this after the
    /// ordinary submission. Ground/free/standalone callers are unchanged.
    pub(super) fn set_native_object_receiver(&mut self){self.3=true;}
    pub(super) fn set_native_late_continuous(&mut self){self.4=true;}

    /// Optional first visible plane from this sample's existing contact query.
    /// The caller still owns all heat, receipt and sound decisions.
    pub fn set_surface(&mut self, surface: Option<(Vec3, Vec3)>) {
        self.1 = surface.and_then(|(p, n)| {
            let sample = self.0.as_ref()?;
            let dir = p - sample.eye.translation;
            if !p.is_finite() || dir.dot(*sample.eye.forward()) <= 0. {
                return None;
            }
            let n = n.try_normalize()?;
            Some((p, if n.dot(dir) > 0. { -n } else { n }))
        });
    }
}

pub struct Sample {
    pub id: &'static str,
    pub aim: Aim,
    pub eye: Transform,
    pub equipped: bool,
    /// True only on a fresh authority receipt for this tool.
    pub pulse: bool,
    /// Existing catalog values, in metres and seconds.
    pub reach: f32,
    pub width: Option<f32>,
    pub interval: f32,
    /// Space between the eye and the support surface, in metres.
    pub clearance: f32,
}

fn animate(mut view: ResMut<ToolView>, mut frame: ResMut<Frame>,time:Res<Time>,mut gate:ResMut<ObjectPaintGate>){
    gate.0=[None;2]; // no stale approval across a frame or release
    if let Some(sample)=view.0.take(){
        let object=std::mem::take(&mut view.3);let late=std::mem::take(&mut view.4);
        frame.late_pending=false;
        if late&&sample.equipped&&!matches!(sample.id,"atem"|"feuerstock")&&sample.aim==Aim::Blocked{
            view.1=None;view.2=None;frame.step_late_pending(sample,time.delta_secs());
        }else{frame.step_with_object_action(sample,time.delta_secs(),view.1.take(),view.2.take(),object);}
    } else if !frame.id.is_empty() {
        *frame = Frame {
            reduced: frame.reduced,
            ..default()
        };
    }
}

// The only clock here animates existing paint. Switching, losing visibility
// or invalidating the scene must invalidate every previous source immediately.
impl Frame {
    /// One actual held continuous frame whose current contact will be checked
    /// after actual scene propagation. Advance only the existing visual clock;
    /// no guessed endpoint, receipt or retained receiver during the interim.
    fn step_late_pending(&mut self,s:Sample,dt:f32){
        if self.id!=s.id||!s.equipped||!dt.is_finite()||dt<0.{let reduced=self.reduced;*self=Self{reduced,..default()};}
        if !s.equipped||!dt.is_finite()||dt<0.{return;}
        self.id=s.id;self.eye=s.eye;self.equipped=true;self.width=s.width;self.clearance=s.clearance;
        self.end=None;self.surface=None;self.splash=None;self.object_receiver=false;self.hot=false;self.flash=0.;
        if !self.active{self.age=0.;}else{self.age+=dt;}
        self.active=true;self.opacity+=(1.-self.opacity).clamp(0.,18.*dt);
        self.late_pending=true;self.previous=Aim::Blocked;
    }
    /// Consume current post-scene optical sample once, never advance Animate
    /// twice. The caller already proved same current source/actor/receiver.
    pub(super) fn resolve_late_continuous(&mut self,s:Sample,surface:Option<(Vec3,Vec3)>,object:bool)->bool{
        if !std::mem::take(&mut self.late_pending)||!self.equipped||!s.equipped||self.id!=s.id||s.pulse
            ||!self.eye.translation.is_finite()||self.eye.translation.distance(s.eye.translation)>0.002
            ||self.eye.rotation.dot(s.eye.rotation).abs()<0.99995{return false;}
        // Clear first; a current blocked/invalid sample cannot expose any
        // previous endpoint or impact. No new action/receipt/clock here.
        self.end=None;self.surface=None;self.object_receiver=false;self.splash=None;self.hot=false;self.flash=0.;
        let surface=surface.and_then(|(p,n)|{let n=n.try_normalize()?;let forward=p-self.eye.translation;
            (p.is_finite()&&forward.dot(*self.eye.forward())>0.).then_some((p,if n.dot(forward)>0.{-n}else{n}))});
        self.end=match s.aim{
            Aim::Contact(p)=>surface.filter(|(q,_)|q.distance(p)<=0.002).map(|(q,_)|q),
            Aim::Exposed|Aim::Blocked=>surface.map(|(p,_)|p),
            Aim::Free=>Some(self.eye.translation+self.eye.forward()*s.reach),
            Aim::Idle=>None,
        }.filter(|p|p.is_finite());
        self.surface=surface.filter(|_|self.end.is_some());self.object_receiver=object&&self.surface.is_some();
        self.previous=s.aim;self.end.is_some()
    }
    #[cfg(test)]
    fn step(&mut self, s: Sample, dt: f32) {
        self.step_with_surface(s, dt, None)
    }

    #[cfg(test)]
    fn step_with_surface(&mut self, s: Sample, dt: f32, surface: Option<(Vec3, Vec3)>) {
        self.step_with_action(s, dt, surface, None)
    }

    fn step_with_object_action(&mut self,s:Sample,dt:f32,surface:Option<(Vec3,Vec3)>,trigger:Option<bool>,object:bool){
        // Idle may retain the prior object's original visual fade, but only
        // the next actual late scope can make it visible. On receiver-kind
        // changes, never lend a previous object's endpoint/flash to ground.
        let prior=self.object_receiver;
        let object=if s.aim==Aim::Idle{prior&&self.id==s.id&&s.equipped}else{object&&surface.is_some()};
        if prior!=object&&s.aim!=Aim::Idle{
            // The new current receiver owns the endpoint/impact only. Keep
            // the action envelope/phase of the same continuous held sample;
            // changing tree to ground must not restart its trigger animation.
            let keep=self.id==s.id&&self.equipped&&s.equipped&&!matches!(s.id,"atem"|"feuerstock");
            self.end=None;self.surface=None;self.splash=None;self.hot=false;self.flash=0.;
            if !keep{self.active=false;self.opacity=0.;}
        }
        self.step_with_action(s,dt,surface,trigger);
        self.object_receiver=object&&self.equipped&&self.end.is_some()&&self.surface.is_some();
    }

    fn step_with_action(
        &mut self,
        s: Sample,
        dt: f32,
        surface: Option<(Vec3, Vec3)>,
        trigger: Option<bool>,
    ) {
        if self.id != s.id || !s.equipped || !dt.is_finite() || dt < 0. {
            *self = Self {
                reduced: self.reduced,
                ..default()
            };
        }
        if self.previous == Aim::Idle && s.aim != Aim::Idle {
            // Pressing again during release must not paint the previous
            // world target while waiting for the new tool receipt.
            self.active = false;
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
        if s.aim != Aim::Idle {
            self.surface = surface;
        } else if let Some((point, normal)) = self.surface {
            let delta = s.eye.rotation * self.eye.rotation.inverse();
            self.surface = Some((
                s.eye.translation + delta * (point - self.eye.translation),
                delta * normal,
            ));
        }
        self.id = s.id;
        self.eye = s.eye;
        self.equipped = s.equipped;
        self.width = s.width;
        self.clearance = s.clearance;
        if !s.equipped
            || (s.aim == Aim::Blocked && self.surface.is_none())
            || !dt.is_finite()
            || dt < 0.
        {
            self.end = None;
            self.opacity = 0.;
            self.splash = None;
            self.active = false;
            self.surface = None;
            self.hot = false;
            self.flash = 0.;
            self.previous = Aim::Idle;
            return;
        }

        let impulse = matches!(s.id, "atem" | "feuerstock");
        let free = matches!(s.aim, Aim::Free | Aim::Exposed | Aim::Blocked);
        let new_free = free && self.previous == Aim::Idle;
        let touch = matches!(s.aim, Aim::Contact(_));
        self.age += dt;
        // Only a fresh receipt at a verified visible plane can start heat.
        // Allow tiny render-origin roundoff, not a new aim target.
        const CONTACT_EPS_M: f32 = 0.002;
        const CONTACT_NORMAL_DOT: f32 = 0.9995;
        const CONTACT_FADE_S: f32 = 0.32;
        let same_point = |a: Vec3, b: Vec3| {
            a.is_finite() && b.is_finite() && a.distance_squared(b) <= CONTACT_EPS_M.powi(2)
        };
        let plane = surface.and_then(|(p, n)| {
            let normal = n.try_normalize()?;
            match s.aim {
                Aim::Contact(point) if same_point(p, point) => Some((p, normal)),
                Aim::Exposed if p.is_finite() => Some((p, normal)),
                _ => None,
            }
        });
        self.splash = match s.aim {
            Aim::Contact(_) if s.pulse => plane.map(|(p, n)| (p, n, 0.)),
            Aim::Contact(_) | Aim::Exposed => self.splash.and_then(|(p, n, t)| {
                let (current_p, current_n) = plane?;
                (t + dt < CONTACT_FADE_S
                    && same_point(p, current_p)
                    && n.dot(current_n) >= CONTACT_NORMAL_DOT)
                    .then_some((p, n, t + dt))
            }),
            Aim::Idle => self.splash.and_then(|(p, n, t)| {
                (t + dt < CONTACT_FADE_S).then_some((p, n, t + dt))
            }),
            _ => None,
        };
        self.hot = (touch || s.aim == Aim::Exposed) && self.splash.is_some();
        self.flash = if self.hot {
            self.splash.map_or(0., |(_, _, t)| 1. - t / CONTACT_FADE_S)
        } else {
            0.
        };
        let start = match trigger {
            Some(fired) if impulse => fired,
            Some(_) => !self.active && (free || touch),
            None if impulse => new_free || (free && self.age >= s.interval) || (touch && s.pulse),
            None => new_free || (touch && s.pulse && !self.active),
        };
        if start {
            self.age = 0.;
        }
        if free || (touch && (start || self.active)) {
            if !impulse || start || self.active {
                self.end = match s.aim {
                    Aim::Blocked | Aim::Exposed | Aim::Free => Some(self.surface.map_or_else(
                        || s.eye.translation + s.eye.forward() * s.reach,
                        |(point, _)| point,
                    )),
                    Aim::Contact(p) => Some(p),
                    _ => None,
                };
            }
            self.active = !impulse || start || (self.active && self.age < s.interval.min(0.64));
        } else {
            // Complete the visible puff or strike on a one-frame tap. A
            // release can never start another pulse or prolong a held loop.
            self.active = impulse && self.active && self.age < s.interval.min(0.64);
        }
        // The existing painter uses the stroke endpoint/plane for its impact
        // geometry. A matched fade stays on the original confirmed plane, even
        // when the surface is now exposed. Never move an old accent to new aim.
        if self.hot
            && self.end.is_some()
            && let Some((point, normal, _)) = self.splash
        {
            self.end = Some(point);
            self.surface = Some((point, normal));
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
            self.surface = None;
            self.hot = false;
            self.flash = 0.;
        }
    }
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
            clearance: 1.5,
        }
    }

    #[test]
    fn use_starts_before_snow_changes_but_dry_contacts_do_not_repeat_impacts() {
        for &id in &IDS[..10] {
            let p = Vec3::NEG_Z;
            let surface = Some((p, Vec3::Z));
            let mut f = Frame::default();
            let hit = Aim::Contact(p);
            f.step_with_action(sample(id, hit, false), 0.03, surface, Some(true));
            assert!(f.active && !f.hot && f.flash == 0.);
            f.step_with_action(sample(id, hit, true), 0.03, surface, Some(false));
            assert!(f.hot && f.flash == 1.);
            f.step_with_action(sample(id, hit, false), 0.05, surface, Some(false));
            assert!(f.hot && f.flash > 0. && f.flash < 1.);
            f.step_with_action(sample(id, Aim::Blocked, false), 0.03, surface, Some(false));
            assert!(f.active && !f.hot && f.flash == 0. && f.splash.is_none());
        }
    }

    #[test]
    fn confirmed_contact_fade_stays_on_original_plane_or_is_suppressed() {
        let p = Vec3::NEG_Z;
        let n = Vec3::Z;
        for &id in &IDS[..10] {
            let mut f = Frame::default();
            let fire_at = |f: &mut Frame, point, normal| {
                f.step_with_action(
                    sample(id, Aim::Contact(point), true),
                    0.03,
                    Some((point, normal)),
                    Some(true),
                );
                assert!(f.hot && f.flash == 1.);
                assert_eq!(f.splash, Some((point, normal, 0.)));
            };
            fire_at(&mut f, p, n);
            // A legal new nearby aim is not confirmation of another melt.
            let nearby = p + Vec3::X * 0.02;
            f.step_with_action(
                sample(id, Aim::Contact(nearby), false),
                0.03,
                Some((nearby, n)),
                Some(false),
            );
            assert!(!f.hot && f.flash == 0. && f.splash.is_none());
            fire_at(&mut f, p, n);
            // Same point but a different plane (e.g. another branch face).
            f.step_with_action(
                sample(id, Aim::Contact(p), false),
                0.03,
                Some((p, Vec3::Y)),
                Some(false),
            );
            assert!(!f.hot && f.flash == 0. && f.splash.is_none());
            fire_at(&mut f, p, n);
            // Permit tiny reprojection roundoff without moving the accent.
            f.step_with_action(
                sample(id, Aim::Exposed, false),
                0.05,
                Some((p + Vec3::X * 0.001, n)),
                Some(false),
            );
            assert!(f.hot && f.flash > 0. && f.flash < 1.);
            assert_eq!(f.end, Some(p));
            assert_eq!(f.surface, Some((p, n)));
            assert_eq!(f.splash, Some((p, n, 0.05)));
            f.step_with_action(
                sample(id, Aim::Exposed, false),
                0.03,
                Some((nearby, n)),
                Some(false),
            );
            assert!(!f.hot && f.flash == 0. && f.splash.is_none());
            // Returning to the old dry point cannot replay a lost receipt.
            f.step_with_action(
                sample(id, Aim::Exposed, false),
                0.03,
                Some((p, n)),
                Some(false),
            );
            assert!(!f.hot && f.flash == 0. && f.splash.is_none());
            fire_at(&mut f, p, n);
            f.step_with_action(
                sample(id, Aim::Exposed, false),
                0.33,
                Some((p, n)),
                Some(false),
            );
            assert!(!f.hot && f.flash == 0. && f.splash.is_none());
            // Neither a receipt without its plane nor a mismatched point can
            // create an impact, even though its primary stroke may still start.
            f.step_with_action(sample(id, Aim::Contact(p), true), 0.03, None, Some(true));
            assert!(!f.hot && f.flash == 0. && f.splash.is_none());
            f.step_with_action(
                sample(id, Aim::Contact(p), true),
                0.03,
                Some((nearby, n)),
                Some(true),
            );
            assert!(!f.hot && f.flash == 0. && f.splash.is_none());
        }
    }

    #[test]
    fn missing_view_drops_held_stroke_and_contact_on_the_next_update() {
        let mut app = App::new();
        app.insert_resource(Time::<()>::default())
            .init_resource::<ToolView>()
            .init_resource::<ObjectPaintGate>()
            .insert_resource(Frame {
                reduced: true,
                ..default()
            })
            .add_systems(Update, animate);
        app.world_mut().resource_mut::<ToolView>().submit(sample(
            "lava_gun",
            Aim::Contact(Vec3::NEG_Z),
            true,
        ));
        app.world_mut()
            .resource_mut::<ToolView>()
            .set_surface(Some((Vec3::NEG_Z, Vec3::Z)));
        app.update();
        let f = app.world().resource::<Frame>();
        assert!(f.active && f.end.is_some() && f.splash.is_some());
        assert_eq!(f.clearance, 1.5);
        app.update();
        let f = app.world().resource::<Frame>();
        assert!(f.reduced && !f.equipped && !f.active && f.end.is_none() && f.splash.is_none());
    }

    #[test]
    fn late_continuous_replaces_only_current_optical_endpoint_without_second_clock(){
        let mut f=Frame::default();
        f.step_with_object_action(sample("lava_gun",Aim::Contact(Vec3::NEG_Z),true),0.05,
            Some((Vec3::NEG_Z,Vec3::Z)),Some(true),true);
        assert!(f.object_receiver&&f.hot&&f.end.is_some());
        f.step_late_pending(sample("lava_gun",Aim::Blocked,false),0.02);
        assert!(f.late_pending&&f.active&&f.end.is_none()&&!f.hot&&!f.object_receiver&&f.splash.is_none());
        let (age,opacity)=(f.age,f.opacity);
        let hit=Vec3::NEG_Z*2.;
        assert!(f.resolve_late_continuous(sample("lava_gun",Aim::Contact(hit),false),Some((hit,Vec3::Z)),true));
        assert_eq!((f.age,f.opacity),(age,opacity));assert_eq!(f.end,Some(hit));
        assert!(f.object_receiver&&!f.hot&&f.splash.is_none());
        assert!(!f.resolve_late_continuous(sample("lava_gun",Aim::Contact(hit),false),Some((hit,Vec3::Z)),true));
    }

    #[test]
    fn unknown_catalog_entry_cannot_reuse_the_previous_sample() {
        let mut view = ToolView::default();
        view.submit(sample("atem", Aim::Free, false));
        view.submit(sample("unregistered", Aim::Free, false));
        assert!(view.0.is_none());
    }

    #[test]
    fn one_frame_tap_finishes_one_visual_impulse_but_never_replays_the_old_hit() {
        for (id, interval) in [("atem", 1.), ("feuerstock", 0.25)] {
            let input = |aim, pulse| Sample {
                interval,
                ..sample(id, aim, pulse)
            };
            for fps in [15., 30., 60., 144.] {
                let mut f = Frame::default();
                let dt = 1. / fps;
                let hit = Aim::Contact(Vec3::NEG_Z);
                f.step(input(hit, true), dt);
                f.step(input(Aim::Idle, false), dt);
                assert!(f.active && f.end.is_some());
                f.step(input(hit, false), dt);
                assert!(!f.active && f.end.is_none());
                f.step(input(hit, true), dt);
                for _ in 0..fps as usize {
                    f.step(input(Aim::Idle, false), dt);
                }
                assert!(!f.active && f.end.is_none() && f.opacity == 0.);
            }
        }
    }

    #[test]
    fn quick_repress_drops_the_old_point_before_a_new_receipt() {
        let mut f = Frame::default();
        let hit = Aim::Contact(Vec3::NEG_Z);
        f.step_with_surface(
            sample("lava_gun", hit, true),
            0.07,
            Some((Vec3::NEG_Z, Vec3::Z)),
        );
        f.step(sample("lava_gun", Aim::Idle, false), 0.016);
        assert!(f.opacity > 0. && f.splash.is_some() && !f.hot && f.flash == 0.);
        let mut next = sample("lava_gun", Aim::Contact(Vec3::X), false);
        next.eye.rotation = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
        f.step(next, 0.016);
        assert!(f.end.is_none() && f.splash.is_none());
        assert_eq!(f.opacity, 0.);
    }

    #[test]
    fn approach_shortens_both_jets_without_authorizing_heat_or_reusing_a_stale_wall() {
        let mut frame = Frame::default();
        let mut view = ToolView::default();
        let id = "doppel_unkrautbrenner";
        for d in [0.98, 0.62, 0.35, 0.19] {
            let contact = Vec3::NEG_Z * d;
            view.submit(sample(id, Aim::Blocked, false));
            view.set_surface(Some((contact, Vec3::NEG_Z)));
            frame.step_with_surface(view.0.take().unwrap(), 1. / 60., view.1.take());
            assert!(frame.active && !frame.hot && frame.splash.is_none());
            assert_eq!(frame.end, Some(contact));
            assert_eq!(frame.surface, Some((contact, Vec3::Z)));
        }
        view.submit(sample(id, Aim::Blocked, false));
        view.set_surface(Some((Vec3::NEG_Z, Vec3::ZERO)));
        frame.step_with_surface(view.0.take().unwrap(), 1. / 60., view.1.take());
        assert!(!frame.active && frame.end.is_none());
        view.submit(sample(id, Aim::Blocked, false));
        view.set_surface(Some((Vec3::NEG_Z, Vec3::Z)));
        view.submit(sample(id, Aim::Free, false));
        assert!(view.1.is_none());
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
        f.step_with_surface(
            sample("lava_gun", target, true),
            0.1,
            Some((Vec3::NEG_Z, Vec3::Z)),
        );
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
