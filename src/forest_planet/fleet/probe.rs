//! Opt-in native sandbox take. Normal play and the career never enter here.
use super::*;

impl Fleet {
    pub(super) fn probe_step(
        &mut self,
        play: &mut GlobePlay,
        world: &WorldView,
        stream: &GlobalStreamRender,
        dt: f64,
    ) {
        self.demo_time += dt;
        let t = self.demo_time;
        let i = self.index.unwrap();
        self.orbit = if i == UFO { -0.4 } else { 1.04 };
        self.cockpit = false;
        let mut input = Controls::default();
        let mode = match i {
            0 => {
                input.drive = if t < 0.7 {
                    0.
                } else if t < 1.6 {
                    1.
                } else if t < 3.4 {
                    -1.
                } else {
                    0.
                };
                input.manual = true;
                self.cockpit = (2.0..2.48).contains(&t);
                if self.cockpit {
                    self.orbit = 0.;
                }
                if t >= 4.5 && self.driven && t < 4.8 {
                    self.dismount(world, play).expect("G-Klasse aussteigen");
                    println!(
                        "FLEET_PROBE EXIT distance_m={:.3} receipts={} area_m2={} frost_m2={} balance={}",
                        self.travel,
                        play.total_receipts,
                        play.economy.area(),
                        play.frost.thawed_area_m2(),
                        play.economy.balance()
                    );
                }
                if !self.driven {
                    if t < 4.8 {
                        return;
                    }
                    self.driven = true;
                    self.reset();
                }
                self.menu = (5.0..5.5).contains(&t);
                if t < 2.5 { Mode::Auto } else { Mode::Manual }
            }
            PLANE => {
                // Transport only. Try both commands during the same flight.
                input.drive = f64::from((t < 1.88) as u8);
                input.manual = true;
                self.cockpit = (2.0..2.48).contains(&t);
                if t < 2.26 { Mode::Auto } else { Mode::Manual }
            }
            UFO => {
                // Reference camera and first activation match the E274 take.
                self.cockpit = (3.0..4.5).contains(&t);
                if self.cockpit {
                    self.orbit = 0.;
                }
                input.drive = if (0.85..4.65).contains(&t) { 1. } else { 0. };
                input.manual = t >= 4.5;
                if t < 0.85 || t >= 8.6 {
                    Mode::Off
                } else if t < 3.0 {
                    Mode::Auto
                } else {
                    Mode::Manual
                }
            }
            _ => {
                // Let the real search choose a house before making a full
                // manual orbit, then lift toward the roof ridge and stop.
                let side = if i == HOVER { -1. } else { 1. };
                input.drive = f64::from(((0.85..1.45).contains(&t)) as u8);
                input.manual = t >= 3.65;
                input.lateral = if (3.3..5.9).contains(&t) {
                    side * std::f64::consts::TAU / (2.6 * self.profiles.manual_slew_rad_s)
                } else {
                    0.
                };
                input.reach = if (4.72..4.89).contains(&t) {
                    1.
                } else if (5.7..5.96).contains(&t) {
                    -1.
                } else {
                    0.
                };
                if t < 0.85 || t >= 6.8 {
                    Mode::Off
                } else if t < 3.3 {
                    Mode::Auto
                } else {
                    Mode::Manual
                }
            }
        };
        if self.work.mode != mode {
            self.work.switch(mode);
        }
        if self.manual_roof() {
            self.orbit = self.work.lateral;
        }
        self.step(play, world, stream, input, dt)
            .expect("fleet work");
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn record(
    mut c: Commands,
    mut f: ResMut<Fleet>,
    mut play: ResMut<GlobePlay>,
    pilot: Res<Pilot>,
    world: Res<WorldView>,
    names: Query<(Entity, &Name)>,
    transforms: Query<(&Transform, Option<&ChildOf>)>,
    mut exit: MessageWriter<AppExit>,
    mut clip: Local<Option<bool>>,
    mut last: Local<(usize, u32)>,
) {
    let Some(out) = f.demo.clone() else { return };
    let i = f.index.unwrap();
    let t = f.demo_time;
    let takes: &[(f64, &str)] = match i {
        0 => &[
            (0.62, "vorher"),
            (1.82, "fahrt"),
            (2.24, "cockpit"),
            (3.43, "zurueck"),
            (4.96, "einstieg"),
            (5.18, "garage"),
        ],
        UFO => &[
            (0.62, "vorher"),
            (1.82, "arbeit"),
            (3.55, "cockpit"),
            (4.94, "manuell"),
            (8.35, "trocken"),
            (8.96, "aus"),
        ],
        _ => &[
            (0.62, "vorher"),
            (1.18, "front"),
            (1.82, "arbeit"),
            (2.43, "haus"),
            (3.48, "pause"),
            (3.98, "manuell"),
            (4.62, "schwenk"),
            (5.28, "hoch"),
            (6.6, "rundum"),
            (7.04, "aus"),
        ],
    };
    let still = takes.get(f.demo_shot).is_some_and(|(at, _)| t >= *at);
    if !still
        && t > 0.
        && *clip.get_or_insert_with(|| std::env::var_os("FOREST_FLEET_CLIP").is_some())
    {
        let tick = (t * 8.) as u32;
        if *last != (i, tick) {
            *last = (i, tick);
            c.spawn(Screenshot::primary_window())
                .observe(save_to_disk(out.join(format!("frame-{i}-{tick:03}.png"))));
        }
    }
    if let Some(&(when, tag)) = takes.get(f.demo_shot) {
        if t < when {
            return;
        }
        std::fs::create_dir_all(&out).unwrap();
        c.spawn(Screenshot::primary_window())
            .observe(save_to_disk(out.join(format!("{}-{tag}.png", i + 1))));
        println!(
            "FLEET_PROBE id={} shot={} t={:.3} mode={:?} active={} speed={:.2} altitude={:.2} area_m2={:.6} rate={:.3} kwh={:.6} contacts={} last_m2={:.6} status={}",
            f.profiles.tiers[i].id,
            tag,
            t,
            f.work.mode,
            f.work.active,
            f.speed,
            f.altitude,
            play.economy.area(),
            f.rate,
            f.garage.battery[i],
            f.work.contacts.len(),
            f.work.last_m2,
            play.status
        );
        if matches!(i, 2 | HOVER) {
            let p = &f.profiles.tiers[i];
            let at = f.work.target(p, f.dir, f.heading);
            let target = pilot
                .frame
                .body_to_local(
                    f.work
                        .aim_body
                        .unwrap_or_else(|| drive::surface(&world, &play.frost, at)),
                )
                .as_vec3();
            let entity = |name: &str| {
                names
                    .iter()
                    .find(|(_, n)| n.as_str() == name)
                    .map(|(e, _)| e)
            };
            if let (Some(mut e), Some(y), Some(x)) = (
                entity("Heat_Aux"),
                entity("Joint_HeatYaw"),
                entity("Joint_HeatPitch"),
            ) {
                let mut m = Transform::IDENTITY;
                while let Ok((tr, parent)) = transforms.get(e) {
                    m = tr.mul_transform(m);
                    let Some(parent) = parent else {
                        break;
                    };
                    e = parent.parent();
                }
                let axis = m.rotation * Vec3::NEG_Z;
                let err = axis.angle_between(target - m.translation).to_degrees();
                let yaw = transforms
                    .get(y)
                    .unwrap()
                    .0
                    .rotation
                    .to_euler(EulerRot::YXZ)
                    .0
                    .to_degrees();
                let pitch = transforms
                    .get(x)
                    .unwrap()
                    .0
                    .rotation
                    .to_euler(EulerRot::XYZ)
                    .0
                    .to_degrees();
                println!(
                    "FLEET_AIM id={} shot={} house={} marks={} height={:.2} m",
                    p.id,
                    tag,
                    f.work.tracker.building,
                    play.object_marks.snapshot().entries.len(),
                    f.work.aim_body.map_or(0., |pt| pt.length()
                        - drive::surface(&world, &play.frost, pt.normalize()).length())
                );
                println!(
                    "FLEET_HEAD id={} shot={} yaw_deg={yaw:.2} pitch_deg={pitch:.2} error_deg={err:.3}",
                    p.id, tag
                );
            }
        }
        f.demo_shot += 1;
    } else if t > takes.last().unwrap().0 + 0.58 {
        if i == UFO {
            exit.write(AppExit::Success);
            return;
        }
        f.board(i + 1, &pilot, &mut *play, &world).unwrap();
        // Begin each leg at the same station. Never clear or replace the
        // frost ledger between vehicles, including overlapping work.
        f.dir = f.home;
        f.heading = f.home_heading;
        f.demo_time = 0.;
        f.demo_shot = 0;
    }
}
