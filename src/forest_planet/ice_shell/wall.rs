//! Adjacent pick pair requested by the integration owner. Replay the same
//! two world-space rays after camera and live graphics changes. The test
//! uses the unchanged tool; no camera-distance rule can extend its reach.
use super::*;
use crate::{
    cozy_menu::ForestGraphicsLevel::{self, Balanced, High, Low},
    global_decor_render::{DecorScene, ice_material::IcePalette},
    preview_aim::{AimRay, SceneKind},
};

// Pick a point over the broad face of a log, not over an overhanging
// silhouette. Measure the original support *before* melting anything.
pub(super) fn backed(p: &Probe, eye: DVec3, target: DVec3) -> bool {
    let origin = p.basis.local_to_body(eye);
    let forward = (p.basis.local_to_body(target) - origin).normalize();
    let ray = AimRay::new(
        p.frame.body_to_local(origin).as_vec3(),
        p.frame.vector_to_local(forward).as_vec3(),
        p.play.economy.selected().reach_m,
    )
    .unwrap();
    let hits = p.scene.collect_with_surfaces(ray).unwrap();
    let backing = hits
        .iter()
        .filter(|h| h.hit.kind == SceneKind::SolidBlocker)
        .map(|h| h.hit.distance_m)
        .min_by(f32::total_cmp);
    println!(
        "ICE_WALL_SUPPORT before={backing:?} hits={:?}",
        hits.iter().map(|h| h.hit).collect::<Vec<_>>()
    );
    backing.is_some_and(|distance| (0.363..0.427).contains(&distance))
}

pub(in super::super) struct Wall {
    origin: DVec3,
    target: DVec3,
    neighbor: Option<(DVec3, Vec3)>,
    balance: f64,
    area: f64,
    revision: u64,
    level: ForestGraphicsLevel,
}
impl Wall {
    pub(super) fn start(p: &Probe, eye: DVec3, target: DVec3) -> Self {
        Self {
            origin: eye,
            target,
            neighbor: None,
            balance: p.play.economy.balance(),
            area: p.play.economy.area(),
            revision: p.play.object_marks.revision(),
            level: [Low, Balanced, High][p.world.resource::<IcePalette>().level],
        }
    }
    pub(super) fn heat_next(&self, p: &mut Probe) {
        let (shift, _) = self.neighbor.expect("adjacent pick");
        p.tool("grosser_flammenwerfer");
        assert!(
            p.apply(self.origin + shift, self.target + shift, 1, true),
            "adjacent heat must change the original wall"
        );
        assert_eq!(self.revision + 1, p.play.object_marks.revision());
        assert_eq!(
            (self.area, self.balance),
            (p.play.economy.area(), p.play.economy.balance())
        );
        println!(
            "ICE_WALL_ADJACENT accepted=1 revision={} area={} wallet={}",
            self.revision + 1,
            self.area,
            self.balance
        );
    }

    // The short breath probe alone could never reach the floor at this
    // height. Aim through the *same* exposed wood at the original terrain
    // with an owned, longer tool, and require a positive ground witness behind it.
    fn blocked_ground(&self, p: &Probe, hit: DVec3) -> f64 {
        let tool = p
            .play
            .economy
            .tools()
            .iter()
            .find(|t| t.id == "grosser_flammenwerfer")
            .unwrap();
        let source = p.basis.local_to_body(self.origin + DVec3::Y * 0.21);
        let forward = (hit - source).normalize();
        let view = &p.view.terrain;
        let reach = f64::from(tool.reach_m);
        let ground = crate::global_heat::first_ground_contact(
            view,
            &p.play.frost,
            SNOW_M,
            source,
            forward,
            reach,
            None,
        )
        .expect("a real ground crossing behind the log");
        let aim = BodyHeatAim {
            frame: p.frame,
            origin: source,
            forward,
            eye_height_m: source.length() - view.ground_radius_m(source.normalize()).unwrap(),
        };
        let picked =
            resolve_heat_target(p.world, p.scene, view, &p.play.frost, tool, aim, SNOW_M).unwrap();
        let HeatTarget::Blocked { distance_m } = picked else {
            panic!("exposed log must stop the long ray, got {picked:?}");
        };
        assert!(distance_m < ground.distance_m);
        assert!((distance_m - source.distance(hit)).abs() < 0.0001);
        ground.distance_m
    }

    fn check(&mut self, p: &Probe, far: bool) {
        let before = (self.revision, self.area, self.balance);
        let after = (
            p.play.object_marks.revision(),
            p.play.economy.area(),
            p.play.economy.balance(),
        );
        assert_eq!(after, before, "read-only views must not change receipts");
        let body = p.basis.local_to_body(self.origin);
        let forward = (p.basis.local_to_body(self.target) - body).normalize();
        let h = body.length() - p.view.terrain.ground_radius_m(body.normalize()).unwrap();
        let aim = BodyHeatAim {
            frame: p.frame,
            origin: body,
            forward,
            eye_height_m: h,
        };
        let tool = p.play.economy.selected();
        let contact = resolve_heat_target(
            p.world,
            p.scene,
            &p.view.terrain,
            &p.play.frost,
            tool,
            aim,
            SNOW_M,
        )
        .unwrap();
        let HeatTarget::Blocked { distance_m } = contact else {
            panic!("clear wall must block, got {contact:?}");
        };
        let ray = AimRay::new(
            p.frame.body_to_local(body).as_vec3(),
            p.frame.vector_to_local(forward).as_vec3(),
            tool.reach_m,
        )
        .unwrap();
        let hits = p.scene.collect_with_surfaces(ray).unwrap();
        let solid = hits
            .iter()
            .find(|h| {
                h.hit.kind == SceneKind::SolidBlocker
                    && (f64::from(h.hit.distance_m) - distance_m).abs() < 0.0001
            })
            .unwrap_or_else(|| {
                panic!(
                    "no solid GLB for {distance_m:.6} m, got {:?}",
                    hits.iter().map(|h| h.hit).collect::<Vec<_>>()
                )
            });
        let mut e = solid.entity;
        while p.world.get::<DecorScene>(e).is_none() {
            e = p
                .world
                .get::<ChildOf>(e)
                .expect("real cabin parent")
                .parent();
        }
        let base = p.world.get::<DecorScene>(e).unwrap();
        assert!(!base.frost && p.subject.accepts(base.id));
        let ground = self.blocked_ground(p, body + forward * distance_m);
        let offset = self.neighbor.map(|n| n.0).unwrap_or_else(|| {
            let right = (self.target - self.origin).cross(DVec3::Y).normalize();
            for d in [0.13, 0.16, 0.19] {
                for delta in [right, -right, DVec3::Y, -DVec3::Y] {
                    let shift = d * delta;
                    if let Some((_, o)) = p.aim(self.origin + shift, self.target + shift)
                        && p.world.get::<IceFrostAttachment>(o.geometry.mesh).is_some()
                        && p.play.object_marks.coverage_at(&o.site) == Some(1.)
                    {
                        return shift;
                    }
                }
            }
            panic!("no adjacent coating");
        });
        let (_, pick) = p
            .aim(self.origin + offset, self.target + offset)
            .expect("intact ice");
        assert!(
            p.world
                .get::<IceFrostAttachment>(pick.geometry.mesh)
                .is_some()
        );
        assert_eq!(pick.site.id, base.id);
        assert_eq!(p.play.object_marks.coverage_at(&pick.site), Some(1.));
        if let Some((_, rest)) = self.neighbor {
            assert!(rest.distance(pick.site.object_point_m) < 0.0001);
        }
        self.neighbor = Some((offset, pick.site.object_point_m));
        let palette = p.world.resource::<IcePalette>();
        println!(
            "ICE_WALL far={far} tier={} offset={:.3} solid_m={distance_m:.4} ice_m={:.4} ground_behind_m={ground:.4} same_object=true confirmed=1 revision={} area={} wallet={}",
            palette.level,
            offset.length(),
            pick.distance_m,
            self.revision,
            self.area,
            self.balance
        );
    }
}

// Bevy accepts only one screenshot per render target and frame. Keep the
// entire melt sequence on its original camera/profile, then sample the wall.
const NEAR_PHOTO: usize = super::super::RETREAT;
const SWITCH_LOW: usize = NEAR_PHOTO + 1;
pub(in super::super) const FAR: std::ops::Range<usize> = (SWITCH_LOW + 1)..46;

pub(super) fn exercise(w: &mut World, contacts: &mut SystemState<SceneContactQuery>) {
    let route = w.resource::<Route>();
    let tick = route.settled;
    if !route.fired || route.wall.is_none() {
        return;
    }
    let level = match tick {
        SWITCH_LOW => Some(Low),
        35 => Some(Balanced),
        46 => Some(High),
        55 => Some(route.wall.as_ref().unwrap().level),
        _ => None,
    };
    if let Some(level) = level {
        crate::native_visuals::apply_graphics(w, level).expect("actual live profile switch");
        return;
    }
    if !matches!(tick, NEAR_PHOTO | 31 | 42 | 51 | 61) {
        return;
    }
    let basis = route.basis;
    let frame = w.resource::<Pilot>().frame;
    let mut wall = w.resource_mut::<Route>().wall.take().unwrap();
    let far = FAR.contains(&tick);
    w.resource_scope(|w, mut play: Mut<GlobePlay>| {
        let scene = contacts.get(w).expect("wall contacts");
        let view = w.resource::<WorldView>();
        let p = Probe {
            world: w,
            scene: &scene,
            view,
            play: &mut play,
            frame,
            basis,
            subject: Subject::Cabin,
            report: Report::default(),
        };
        wall.check(&p, far);
    });
    let out = w.resource::<Route>().out.join(format!("wall-{tick}.png"));
    w.spawn(Screenshot::primary_window())
        .observe(save_to_disk(out));
    w.resource_mut::<Route>().wall = Some(wall);
}
