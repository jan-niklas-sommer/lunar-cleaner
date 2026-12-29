//! QA only, in the disposable sandbox. Aiming waypoints are in the real
//! village. Every proposal still needs an unobstructed first contact with
//! that specific object, selected tool and real consumed cadence. Only the
//! standard dispatcher can add marks. No fixtures or save restoration.
use super::*;
use crate::{
    global_decor_stream::DecorId,
    global_object_frost::IceFrostAttachment,
    global_object_heat::{
        BodyHeatAim, HeatTarget, PulseOutcome, dispatch_consumed_pulse, resolve_heat_target,
    },
    preview_scene_contact::SceneContactQuery,
};
use bevy::ecs::system::SystemState;
#[path = "wall.rs"]
pub(super) mod wall;

pub(super) struct Revisit {
    marks: crate::global_object_frost::ObjectMarkSnapshot,
    root: Entity,
    exposed: usize,
    totals: (f64, f64),
}

impl Revisit {
    pub(super) fn check(
        proof: &mut Option<Self>,
        shot: &str,
        play: &GlobePlay,
        bridge: &GlobalDecorBridge,
        ice: &Query<(&IceFrostAttachment, &Mesh3d)>,
        meshes: &Assets<Mesh>,
    ) {
        use crate::global_decor_stream::DecorLod::*;
        let expected = match shot {
            "bark-spot" | "pine-revisit" => Some(Lod0),
            "pine-mid" => Some(Lod1),
            "pine-far" => Some(Lod2),
            "pine-away" => None,
            _ => return,
        };
        let marks = play.object_marks.snapshot();
        assert_eq!(marks.entries.len(), 1);
        let id = marks.entries[0].id;
        assert!(Subject::Pine.accepts(id));
        let presence = bridge.decor().presence(id);
        let actual = presence.as_ref().and_then(|p| p.visible);
        let mut draws = ice.iter().filter(|(t, _)| t.id == id);
        let shell = draws.next();
        assert!(draws.next().is_none());
        let exposed = shell.map_or(0, |(t, h)| {
            assert_eq!(Some(t.base), presence.as_ref().unwrap().active_main);
            let Some(bevy::mesh::VertexAttributeValues::Float32x4(colors)) =
                meshes.get(&h.0).unwrap().attribute(Mesh::ATTRIBUTE_COLOR)
            else {
                panic!("no ice coverage");
            };
            colors.iter().filter(|v| v[3] == 0.).count()
        });
        println!(
            "ICE_REVISIT {shot} id={id:?} lod={actual:?} draw={} exposed_vertices={exposed} revision={}",
            shell.is_some(),
            marks.revision
        );
        assert_eq!(expected, actual);
        assert_eq!(shell.is_some(), expected.is_some());
        let totals = (play.economy.area(), play.economy.balance());
        if shot == "bark-spot" {
            assert!(exposed > 0);
            *proof = Some(Self {
                marks,
                root: presence.unwrap().root,
                exposed,
                totals,
            });
            return;
        }
        let original = proof.as_ref().unwrap();
        assert_eq!(marks, original.marks);
        assert_eq!(totals, original.totals);
        if shot == "pine-away" {
            assert!(presence.is_none());
        }
        if shot == "pine-revisit" {
            assert_ne!(original.root, presence.unwrap().root);
            assert_eq!(original.exposed, exposed);
            *proof = None;
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Subject {
    Pine,
    Stone,
    Cabin,
    Trio,
}
impl Subject {
    fn accepts(self, id: DecorId) -> bool {
        match (self, id) {
            (Self::Pine, DecorId::Vegetation(v)) => v.0 == 23199745,
            (Self::Stone, DecorId::Vegetation(v)) => v.0 == 23199753,
            (Self::Cabin, DecorId::Building(b)) => b.village.0 == 353 && b.slot == 1,
            (Self::Trio, DecorId::Vegetation(v)) => matches!(v.0, 905904152 | 905904144),
            (Self::Trio, DecorId::Building(b)) => b.village.0 == 13822 && b.slot == 2,
            _ => false,
        }
    }
    fn shot(self) -> usize {
        match self {
            Self::Pine => 2,
            Self::Stone => 4,
            Self::Cabin => 8,
            Self::Trio => unreachable!(),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    Frozen,
    Spot,
    Part,
    Clear,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Edit {
    subject: Subject,
    pub(super) phase: Phase,
}
pub(super) fn sequence(which: &str) -> Vec<Shot> {
    let mut shots = vec![];
    if which == "trio" {
        for phase in [Phase::Frozen, Phase::Part, Phase::Clear] {
            for mut s in [
                shot(
                    "hollow",
                    [-14.15, -2.58, -33.54],
                    [-13.58, -2.12, -23.0],
                    58.,
                ),
                shot(
                    "glade",
                    [-19.45, -1.90, -34.42],
                    [-14.35, -1.86, -25.1],
                    40.,
                ),
                shot(
                    "boulder",
                    [-11.74, -3.72, -31.23],
                    [-12.91, -4.01, -29.23],
                    36.,
                ),
                shot(
                    "spruce",
                    [-19.55, -2.88, -22.08],
                    [-16.95, -2.13, -26.31],
                    60.,
                ),
                shot("herbs", [-12.1, 0.54, -24.44], [-5.7, 0.68, -17.61], 49.),
            ] {
                if s.name == "hollow" {
                    s.edit = Some(Edit {
                        subject: Subject::Trio,
                        phase,
                    });
                }
                s.state = Some(phase);
                shots.push(s);
            }
        }
        return shots;
    }
    for (subject, key) in [
        (Subject::Pine, "pine"),
        (Subject::Stone, "stone"),
        (Subject::Cabin, "cabin"),
    ] {
        if which != key && which != "all" {
            continue;
        }
        for phase in [Phase::Frozen, Phase::Spot, Phase::Part, Phase::Clear] {
            let mut s = SHOTS[subject.shot()];
            s.edit = Some(Edit { subject, phase });
            shots.push(s);
            if subject == Subject::Pine && phase == Phase::Spot {
                shots.extend([
                    shot("pine-mid", [-48.0, 6.4, -30.5], SHOTS[1].aim, 42.),
                    shot("pine-far", [-47.0, 9.0, -70.4], SHOTS[1].aim, 28.),
                    shot("pine-away", [-209.0, 28.0, -40.0], SHOTS[1].aim, 59.),
                    Shot {
                        name: "pine-revisit",
                        ..SHOTS[2]
                    },
                ]);
            }
            if phase != Phase::Spot && subject != Subject::Stone {
                let mut wide = SHOTS[if subject == Subject::Pine { 1 } else { 5 }];
                wide.state = Some(phase);
                shots.push(wide);
            }
        }
    }
    assert!(
        !shots.is_empty(),
        "FOREST_ICE_THAW must be pine, stone, cabin, trio or all"
    );
    shots
}
#[derive(Default)]
struct Report {
    accepted: usize,
    pulses: usize,
    changed: usize,
    blocked: usize,
    generated: usize,
}

struct Probe<'a, 'w, 's> {
    world: &'a World,
    scene: &'a SceneContactQuery<'w, 's>,
    view: &'a WorldView,
    play: &'a mut GlobePlay,
    frame: LocalFrame,
    basis: LocalFrame,
    subject: Subject,
    report: Report,
}
impl Probe<'_, '_, '_> {
    fn tool(&mut self, key: &str) {
        let economy = &mut self.play.economy;
        let index = economy
            .tools()
            .iter()
            .position(|t| t.id == key)
            .expect("canonical tool");
        economy.purchase(index).expect("sandbox tool");
        assert!(economy.select(index));
    }
    fn aim(
        &self,
        eye: DVec3,
        target: DVec3,
    ) -> Option<(BodyHeatAim, crate::global_object_frost::ObjectFrostContact)> {
        let origin = self.basis.local_to_body(eye);
        let forward = (self.basis.local_to_body(target) - origin).normalize();
        let ground = self.view.terrain.ground_radius_m(origin.normalize())?;
        let eye_height_m = origin.length() - ground;
        if eye_height_m <= SNOW_M {
            return None;
        }
        let aim = BodyHeatAim {
            frame: self.frame,
            origin,
            forward,
            eye_height_m,
        };
        let picked = resolve_heat_target(
            self.world,
            self.scene,
            &self.view.terrain,
            &self.play.frost,
            self.play.economy.selected(),
            aim,
            SNOW_M,
        )
        .expect("real first contact");
        if let HeatTarget::Object(o) = picked {
            if self.subject.accepts(o.site.id) {
                return Some((aim, o));
            }
        }
        None
    }
    fn apply(&mut self, eye: DVec3, target: DVec3, offers: usize, only_shell: bool) -> bool {
        let Some((aim, pick)) = self.aim(eye, target) else {
            self.report.blocked += 1;
            return false;
        };
        let shell = self
            .world
            .get::<IceFrostAttachment>(pick.geometry.mesh)
            .is_some();
        if only_shell && !shell {
            return false;
        }
        if self.play.object_marks.coverage_at(&pick.site) == Some(0.) {
            return false;
        }
        let p = &mut self.play;
        let dt = f64::from(p.economy.selected().pulse_s);
        let mut edits = 0;
        for _ in 0..offers {
            let pulses = p.economy.tick_heat(dt, true, true);
            for pulse in pulses {
                let out = dispatch_consumed_pulse(
                    self.world,
                    self.scene,
                    &self.view.terrain,
                    &mut p.frost,
                    &mut p.economy,
                    &mut p.object_marks,
                    aim,
                    SNOW_M,
                    pulse,
                )
                .expect("consumed native pulse");
                let PulseOutcome::Object(r) = out else {
                    panic!("heat left the selected object");
                };
                assert_eq!(out.newly_thawed_m2(), 0.);
                edits += usize::from(r.changed);
                self.report.pulses += 1;
            }
        }
        self.report.accepted += 1;
        self.report.generated += usize::from(shell);
        self.report.changed += edits;
        if self.report.accepted <= 6 {
            println!(
                "ICE_HIT {:?} {:?} id={:?} surface={:?} shell={shell} point_m={:?} dist={:.3} changed={edits} remaining={:?}",
                self.subject,
                p.economy.selected().id,
                pick.site.id,
                pick.site.surface,
                pick.site.object_point_m,
                pick.distance_m,
                p.object_marks.coverage_at(&pick.site)
            );
        }
        edits > 0
    }

    fn spot(&mut self, s: Shot) -> Option<wall::Wall> {
        // Locate the exact visible face from the photo direction, then move
        // close to it and confirm *again* within breath range.
        self.tool("grosser_flammenwerfer");
        let eye = DVec3::from_array(s.eye);
        let aim = DVec3::from_array(s.aim);
        let right = (aim - eye).cross(DVec3::Y).normalize();
        let dir = (aim - eye).normalize();
        for y in [0., -0.1, 0.12, -0.23, 0.25] {
            let wall = self.subject == Subject::Cabin;
            for dx in if wall {
                [1.50, -1.60, 1.65, -1.8, 1.8, -2., 2.0]
            } else {
                [0., 0.17, -0.17, 0.35, -0.35, 0.55, -0.55]
            } {
                self.tool("grosser_flammenwerfer");
                let Some((_, pick)) = self.aim(eye, aim + right * dx + DVec3::Y * y) else {
                    continue;
                };
                if self
                    .world
                    .get::<IceFrostAttachment>(pick.geometry.mesh)
                    .is_none()
                {
                    continue;
                }
                let target = self.basis.body_to_local(pick.live_body_point);
                self.tool("atem");
                let source = target - dir * 0.36;
                if wall && !wall::backed(self, source, target) {
                    continue;
                }
                if self.apply(source, target, 1, true) {
                    return wall.then(|| wall::Wall::start(self, source, target));
                }
            }
        }
        panic!("no breath contact with {:?}", self.subject);
    }

    fn sweep(&mut self, phase: Phase) {
        self.tool("grosser_flammenwerfer");
        let all = phase == Phase::Clear;
        match self.subject {
            Subject::Pine => {
                let center = DVec3::new(-27.73, 2.50, -19.94);
                let out = DVec3::new(-1., 0., 0.44).normalize();
                let right = DVec3::Y.cross(out);
                if !all {
                    for (height, dx) in [(1.31, 0.), (1.59, 0.), (2.07, -0.83), (2.39, -0.63)] {
                        let target = center + height * DVec3::Y + dx * right;
                        self.apply(target + out * 3., target, 3, false);
                    }
                } else {
                    for i in 0..15 {
                        let target = center + DVec3::Y * (0.29 + 0.32 * f64::from(i));
                        for dx in [0., -0.8, 0.8] {
                            let t = target + dx * right;
                            self.apply(t + out * 3.4 + DVec3::Y * 0.49, t, 17, false);
                        }
                    }
                }
            }
            Subject::Stone => {
                let center = DVec3::new(-28.275, 1.804, -15.213);
                let out = DVec3::new(-0.80, 0., -0.55).normalize();
                let right = DVec3::Y.cross(out);
                if !all {
                    let t = center + DVec3::Y * 0.28 + right * 0.2;
                    self.apply(t + out * 1.1, t, 1, false);
                } else {
                    for side in [out, -out, right, -right] {
                        for h in [0.20, 0.42, 0.59] {
                            let t = center + DVec3::Y * h;
                            self.apply(t + side * 1.2 + DVec3::Y * 0.4, t, 4, false);
                        }
                    }
                    self.apply(center + DVec3::Y * 2., center, 4, false);
                }
            }
            Subject::Trio => {
                let tree = DVec3::new(-16.950, -4.583, -26.308);
                let stone = DVec3::new(-12.913, -4.320, -29.234);
                let hut = DVec3::new(-5.704, -1.980, -17.610);
                let eye = DVec3::new(-14.3, -2.62, -32.66);
                if !all {
                    for y in [0.79, 1.08, 1.38, 1.65, 2.1] {
                        self.apply(eye, tree + DVec3::Y * y, 6, false);
                    }
                    self.apply(eye, stone + DVec3::new(-0.15, 0.26, 0.), 1, false);
                    for y in [0.95, 1.25, 1.55, 1.85, 2.15, 2.45] {
                        let t = hut + DVec3::Y * y;
                        self.apply(t + DVec3::new(-4.9, 0.6, -4.3), t, 5, false);
                    }
                } else {
                    self.trio_nature();
                    self.cabin(true);
                }
            }
            Subject::Cabin => self.cabin(all),
        }
    }

    fn model(&self, wanted: fn(DecorId) -> bool) -> impl Fn(DVec3) -> DVec3 + use<> {
        use crate::global_decor_render::DecorBodyPose;
        let d = self.world.resource::<GlobalDecorBridge>().decor();
        let id = d
            .residents()
            .map(|r| r.id())
            .find(|&id| wanted(id) && self.subject.accepts(id))
            .unwrap();
        let pose = *self
            .world
            .get::<DecorBodyPose>(d.presence(id).unwrap().root)
            .unwrap();
        let basis = self.basis;
        move |v: DVec3| {
            let v = v * pose.scale.as_dvec3();
            basis.body_to_local(pose.origin + pose.x * v.x + pose.y * v.y + pose.z * v.z)
        }
    }

    fn trio_nature(&mut self) {
        let rock = self.model(|id| matches!(id, DecorId::Vegetation(v) if v.0==905904144));
        let pine = self.model(|id| matches!(id, DecorId::Vegetation(v) if v.0==905904152));
        // Sweep across the actual sloping shoulders as well as the crown.
        // Starting only above the centre misses the front of the boulder.
        for x in [-0.71, -0.37, 0., 0.37, 0.71] {
            for z in [-0.43, -0.21, 0., 0.21, 0.43] {
                let t = rock(DVec3::new(x, 0., z));
                self.apply(t + DVec3::Y * 2.4, t, 10, false);
            }
        }
        for n in 0..8 {
            let (s, c) = (std::f64::consts::FRAC_PI_4 * f64::from(n)).sin_cos();
            let dir = DVec3::new(s, 0., c);
            for y in [0.03, 0.19, 0.35] {
                let t = rock(dir * 0.68 + DVec3::Y * y);
                self.apply(t + dir * 1.65 + DVec3::Y * 0.44, t, 10, false);
            }
            for i in 0..18 {
                let t = pine(DVec3::Y * (0.14 + 0.25 * f64::from(i)));
                for dx in [0., 1.02] {
                    let q = t + DVec3::Y.cross(dir) * dx;
                    self.apply(q + dir * 3.1 + DVec3::Y * 0.33, q, 18, false);
                }
            }
        }
        let t = pine(DVec3::Y * 4.);
        self.apply(t + DVec3::Y * 3., t, 10, false);
    }

    fn cabin(&mut self, all: bool) {
        // The GLB uses -Z for the porch and -X for the left wall. Work at
        // the actual published elevations even on steeply sloping terrain.
        let local = self.model(|id| matches!(id, DecorId::Building(_)));
        let mut offer = |target: DVec3, from: DVec3, count| {
            self.apply(local(target + from), local(target), count, false);
        };
        if !all {
            for y in [1.32, 1.65, 1.98, 2.31] {
                offer(
                    DVec3::new(-2.7, y, -0.53),
                    -DVec3::X * 3.4 + DVec3::Y * 0.35,
                    2,
                );
            }
            return;
        }
        for normal in [-DVec3::X, DVec3::Z, DVec3::X, -DVec3::Z] {
            let along = DVec3::Y.cross(normal);
            for i in 0..21 {
                let height = -0.5 + f64::from(i) * 0.30;
                let rise = if height < 0.72 { 1.65 } else { 0.17 };
                for x in [-2.47, 0., 2.47, -1.32, 1.32] {
                    let t = normal * 2.7 + along * x + DVec3::Y * height;
                    offer(t, normal * 3.7 + DVec3::Y * rise, 20);
                }
            }
        }
        // Approach the gable, projecting log ends, porch, sill, raised
        // platform and front step directly. The wall behind a projection
        // is not a valid proxy for its first-contact position.
        for x in [-2.5, 2.5, -0.45, 0.6, -1.55, 1.55] {
            for i in 0..20 {
                let h = -0.31 + f64::from(i) * 0.28;
                let t = DVec3::new(x, h, -4.53);
                offer(
                    t,
                    DVec3::new(0., if h < 0.7 { 1.3 } else { 0.14 }, -2.8),
                    11,
                );
            }
        }
        for z in [0.55, 0.25, 0.85] {
            for y in [1.24, 1.4, 1.55, 1.82] {
                offer(DVec3::new(-2.59, y, z), DVec3::new(-1.3, 0.15, 0.), 6);
            }
        }
        for z in [-4.78, -4.25, -3.2, -1.5, 0., 1.5, 2.8] {
            for x in [-3.1, -2.36, -1.58, -0.77, 0., 0.77, 1.58, 2.36, 3.1] {
                offer(DVec3::new(x, 0., z), DVec3::Y * 7.7, 15);
            }
        }
    }
}

pub(super) fn heat(world: &mut World, contacts: &mut SystemState<SceneContactQuery>) {
    wall::exercise(world, contacts);
    let route = world.resource::<Route>();
    let Some(s) = route.shots.get(route.index).copied() else {
        return;
    };
    let Some(edit) = s.edit else {
        return;
    };
    if edit.phase == Phase::Frozen || route.fired || route.settled < 18 {
        return;
    }
    let basis = route.basis;
    let frame = world.resource::<Pilot>().frame;
    if world.resource::<GlobePlay>().object_scene_frame != Some(frame) {
        return;
    }
    let mut wall = world.resource_mut::<Route>().wall.take();
    world.resource_scope(|world, mut p: Mut<GlobePlay>| {
        let scene = contacts.get(world).expect("native contacts");
        let view = world.resource::<WorldView>();
        let wallet = p.economy.balance();
        let area = p.economy.area();
        let mut probe = Probe {
            world,
            scene: &scene,
            view,
            play: &mut p,
            frame,
            basis,
            subject: edit.subject,
            report: Report::default(),
        };
        if edit.phase == Phase::Spot {
            wall = probe.spot(s);
        } else {
            if let Some(check) = wall.take() {
                check.heat_next(&mut probe);
            }
            probe.sweep(edit.phase);
        }
        let report = probe.report;
        println!(
            "ICE_REPORT {edit:?} rays={} generated={} blocked={} pulses={} changed={} revision={} area={} wallet={}",
            report.accepted, report.generated, report.blocked, report.pulses, report.changed,
            p.object_marks.revision(), p.economy.area(), p.economy.balance()
        );
        assert!(report.changed > 0 && (edit.phase != Phase::Spot || report.generated == 1));
        assert_eq!((wallet, area), (p.economy.balance(), p.economy.area()));
    });
    let mut r = world.resource_mut::<Route>();
    r.wall = wall;
    r.fired = true;
    r.settled = 0;
}
