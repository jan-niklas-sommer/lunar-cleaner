use super::*;

pub(super) fn surface(world: &WorldView, frost: &FrostSurface, dir: DVec3) -> DVec3 {
    let s = world.terrain.sample(dir).expect("unit vehicle direction");
    let depth = SNOW_M * f64::from(frost.frost_at(dir).unwrap_or_default()) / 255.;
    dir * (s.ground_radius_m + depth).max(s.water_surface_radius_m.unwrap_or(0.))
}
pub(super) fn allowed(
    world: &WorldView,
    q: DVec3,
    alt: f64,
    i: usize,
    p: &VehicleProfile,
    cfg: &FleetProfiles,
) -> bool {
    let Some(s) = world.terrain.sample(q) else {
        return false;
    };
    if alt > cfg.clearance_m {
        return true;
    }
    if i != HOVER
        && (s.water == terrain::WaterKind::Lake || s.slope_radians().tan() > cfg.max_grade)
    {
        return false;
    }
    let half = p.front_width_m / 2.;
    if world
        .woody
        .iter()
        .any(|tree| tree.distance_squared(q) * RADIUS.powi(2) < half.powi(2))
    {
        return false;
    }
    !world.support.blocked(s.ground_position())
}
impl Fleet {
    pub(super) fn step(
        &mut self,
        play: &mut GlobePlay,
        world: &WorldView,
        _stream: &GlobalStreamRender,
        input: Controls,
        dt: f64,
    ) -> Result<(), String> {
        let i = self.index.ok_or("Kein Fahrzeug im Sitz")?;
        let p = &self.profiles.tiers[i];
        if !self.garage.owned[i] {
            return Err("Fahrzeug fehlt in der Garage".into());
        }
        if !p.can_heat() {
            self.work.switch(Mode::Off);
        }
        self.work.pending.clear();

        if self.charging {
            if input.drive != 0. || input.climb != 0. || self.work.mode != Mode::Off {
                self.charging = false;
            } else if self.station(self.dir, play) {
                self.speed = 0.;
                self.work.stop();
                self.dirty = true;
                if let Err(e) = self.garage.charge(&self.profiles, &mut play.economy, i, dt) {
                    self.charging = false;
                    return Err(e);
                }
                self.charging = self.garage.battery[i] < p.capacity_kwh;
                if !self.charging {
                    self.msg = "Voll geladen".into()
                }
                return Ok(());
            } else {
                self.charging = false
            }
        }
        let count = (dt / movement_settings().max_substep_s.min(self.profiles.pulse_s))
            .ceil()
            .max(1.) as usize;
        let h = dt / count as f64;
        for _ in 0..count {
            let heating = self.work.heating(input, self.altitude, p);
            let cap = if heating {
                p.work_speed_m_s
            } else {
                p.travel_speed_m_s
            };
            let desired = input.drive * cap;
            let continuing = self.speed.abs() > f64::EPSILON;
            let moving = continuing
                || input.drive != 0.
                || input.climb != 0. && p.climb_m_s > 0.
                || self.altitude > 0.
                || input.steer != 0.;
            let cost = p.energy_kwh(h, moving, heating);
            if cost > self.garage.battery[i] {
                self.speed = 0.;
                self.work.switch(Mode::Off);
                self.altitude = (self.altitude - p.climb_m_s * h).max(0.);
                self.msg = "Akku leer • R zur Basis halten, dann L zum Laden".into();
                continue;
            }
            self.garage.battery[i] -= cost;
            self.dirty |= cost > 0.;
            let accel = p.acceleration_m_s2 * h;
            self.speed += (desired - self.speed).clamp(-accel, accel);
            if p.climb_m_s > 0. {
                let climb = if i == PLANE
                    && self.speed < self.profiles.min_flight_speed_m_s
                    && input.drive <= 0.
                {
                    -1.
                } else if i == PLANE && self.speed < self.profiles.min_flight_speed_m_s {
                    input.climb.min(0.)
                } else {
                    input.climb
                };
                let mut next =
                    (self.altitude + climb * p.climb_m_s * h).clamp(0., p.max_altitude_m);
                if (self.altitude - p.work_altitude_m) * (next - p.work_altitude_m) < 0. {
                    next = p.work_altitude_m
                }
                if next >= self.altitude || allowed(world, self.dir, next, i, p, &self.profiles) {
                    self.altitude = next
                }
            }
            self.steer = input.steer;
            let authority = if i == HOVER || i == UFO || self.altitude > 0. {
                1.
            } else {
                (self.speed / movement_settings().walk_speed_m_s).clamp(-1., 1.)
            };
            let yaw = input.steer * p.turn_rad_s * h * authority;
            if p.aim_m > 0. && self.work.mode == Mode::Manual {
                // Hold world azimuth while driving around a building.
                self.work.lateral = wrap_yaw(self.work.lateral - yaw);
            }
            self.heading = tangent(
                self.heading * yaw.cos() + self.heading.cross(self.dir) * yaw.sin(),
                self.dir,
            );
            let length = self.speed * h;
            if length != 0. {
                let next = step_dir(self.dir, self.heading, length);
                // Sweep the body at substep resolution. The front heaters have
                // no independent collider or downward ray that can snag a ramp.
                let leading = if self.speed > 0. {
                    -p.front_z_m
                } else {
                    -p.wheel_base_m / 2.
                };
                if allowed(world, next, self.altitude, i, p, &self.profiles)
                    && allowed(
                        world,
                        step_dir(next, self.heading, leading),
                        self.altitude,
                        i,
                        p,
                        &self.profiles,
                    )
                {
                    self.dir = next;
                    self.heading = tangent(self.heading, self.dir);
                    self.travel += length.abs();
                    self.spin += length;
                    self.msg.clear();
                } else {
                    self.speed = 0.;
                    self.msg = "Hindernis • zurücksetzen oder abdrehen".into()
                }
            }
            self.work.altitude_m = self.altitude;
            if p.can_heat() {
                self.work.aim(&self.profiles, p, input, h);
            }
            if !heating || !self.work.heating(input, self.altitude, p) {
                self.work.stop();
                continue;
            }
            if !self.work.active {
                self.measured = 0.;
                self.elapsed = 0.;
                self.rate = 0.;
            }
            self.work.active = true;
            self.work.carry += h;
            if self.work.carry + f64::EPSILON >= self.profiles.pulse_s {
                self.work.carry = (self.work.carry - self.profiles.pulse_s).max(0.);
                // The exclusive contact pass consumes this exact position
                // and bearing once against the last propagated scene.
                self.work
                    .pending
                    .push(self.work.shot(self.dir, self.heading));
            }
        }
        // Ease the chase view out to keep the actual outlet and footprint
        // together. The original UFO camera and axis stay independent.
        let working = matches!(i, 2 | HOVER)
            && self.work.mode == Mode::Auto
            && self.altitude <= p.work_altitude_m;
        self.framing += (f64::from(working as u8) - self.framing)
            * (1. - (-dt * self.profiles.manual_slew_rad_s * 3.).exp());
        if self.work.active {
            self.elapsed += dt;
        } else {
            self.rate = 0.;
        }
        Ok(())
    }

    pub(super) fn finish_receipts(&mut self) {
        // Display confirmed work per completed pulse interval. The first
        // second after switching modes must never include previous travel.
        if self.work.active {
            let complete = self.elapsed - self.work.carry;
            if complete > self.profiles.pulse_s * 0.5 {
                self.rate = self.measured / complete;
                if complete >= 1. {
                    self.elapsed = self.work.carry;
                    self.measured = 0.;
                }
            }
        } else {
            self.rate = 0.;
        }
    }
    pub(super) fn pose(
        &self,
        world: &WorldView,
        frame: LocalFrame,
        frost: &FrostSurface,
        now: f32,
    ) -> Transform {
        let i = self.index.unwrap();
        let p = &self.profiles.tiers[i];
        let f = self.heading;
        let right = f.cross(self.dir);
        let mut ground = surface(world, frost, self.dir);
        let mut up = self.dir;
        if self.altitude <= 0. && i != UFO {
            // Chassis follows the wheel/support plane across a crest. Sample
            // both tracks, then raise only by the largest real penetration.
            let span = if p.wheel_base_m > 0. {
                p.wheel_base_m / 2.
            } else {
                p.front_width_m / 2.
            };
            let half = p.front_width_m / 2.;
            let at = |x: f64, z: f64| {
                surface(world, frost, step_dir(step_dir(self.dir, f, z), right, x))
            };
            let (fl, fr, rl, rr) = (
                at(-half, span),
                at(half, span),
                at(-half, -span),
                at(half, -span),
            );
            up = (fr + rr - fl - rl)
                .cross(fl + fr - rl - rr)
                .try_normalize()
                .unwrap_or(up);
            if up.dot(self.dir) < 0. {
                up = -up
            }
            let mut rise = [fl, fr, rl, rr]
                .iter()
                .map(|pos| (*pos - ground).dot(up))
                .fold(f64::NEG_INFINITY, f64::max);
            for x in [-half, 0., half] {
                rise = rise.max(
                    (at(x, -p.front_z_m) - ground).dot(up) - p.front_y_m + p.wheel_radius_m / 2.,
                );
            }
            ground += up * rise;
            if i == HOVER {
                ground += up * art::SKIRT_DEPTH
            }
        }
        let mut t = Transform::from_translation(
            frame
                .body_to_local(ground + self.dir * self.altitude)
                .as_vec3(),
        )
        .looking_to(
            frame.vector_to_local(tangent(f, up)).as_vec3(),
            frame.vector_to_local(up).as_vec3(),
        );
        if i == UFO && self.driven {
            t.translation.y += (now * 1.7).sin() * 0.10 + 0.12;
        }
        if i == PLANE && self.altitude > self.profiles.clearance_m {
            t.rotate_local_z(-self.steer as f32 * 0.18)
        }
        t
    }
    pub(super) fn manual_roof(&self) -> bool {
        self.driven && matches!(self.index, Some(2 | HOVER)) && self.work.mode == Mode::Manual
    }

    /// The gun sight and orbit camera share a single sight line. A higher
    /// shoulder keeps the cab visible when the operator aims above the eaves.
    pub(super) fn gun_view(
        &self,
        world: &WorldView,
        frame: LocalFrame,
        frost: &FrostSurface,
    ) -> Transform {
        let p = &self.profiles.tiers[self.index.unwrap()];
        let head = target::Mount::new(self, world, frame, frost);
        let horizontal = target::bearing(self.dir, self.heading, self.work.lateral);
        let axis = head.axis(p, self.work.shot(self.dir, self.heading));
        let look = self.work.aim_body.unwrap_or(head.pivot + axis * p.aim_m);
        let mut eye = if self.cockpit {
            head.pivot + axis * p.aux_y_m.min(p.front_width_m) * 0.48
        } else {
            let back = self
                .work
                .tracker
                .camera_clearance
                .unwrap_or(p.camera_m)
                .min(p.camera_m);
            let back = back * self.work.pitch.max(0.).cos();
            head.pivot - horizontal * back
                + self.dir * (back * (0.18 + (-self.work.pitch).max(0.).tan()))
        };
        let ground = surface(world, frost, eye.normalize());
        if eye.length() < ground.length() + self.profiles.clearance_m {
            eye = ground + eye.normalize() * self.profiles.clearance_m;
        }
        let direction = (look - eye)
            .try_normalize()
            .filter(|v| v.dot(axis) > 0.)
            .unwrap_or(axis);
        Transform::from_translation(frame.body_to_local(eye).as_vec3()).looking_to(
            frame.vector_to_local(direction).as_vec3(),
            frame.vector_to_local(self.dir).as_vec3(),
        )
    }

    pub(super) fn camera(
        &self,
        world: &WorldView,
        pilot: &mut Pilot,
        stream: &mut GlobalStreamRender,
        camera: &mut Transform,
        play: &GlobePlay,
    ) {
        let i = self.index.unwrap();
        let p = &self.profiles.tiers[i];
        pilot.dir = self.dir;
        pilot.heading = self.heading;
        pilot.frame =
            LocalFrame::from_radial(world.terrain.ground_position(self.dir).unwrap(), self.dir)
                .unwrap();
        stream.set_frame(pilot.frame);
        stream
            .set_observers(&[pilot.dir])
            .expect("vehicle observer");
        if self.manual_roof() {
            *camera = self.gun_view(world, pilot.frame, &play.frost);
            return;
        }
        let (s, c) = self.orbit.sin_cos();
        let back = -self.heading * c - self.heading.cross(self.dir) * s;
        let pitch = (if i == UFO { 0.34 } else { 0.40 } + self.tilt).clamp(0.08, 1.34);
        let base = surface(world, &play.frost, self.dir);
        let mut focus = DVec3::ZERO;
        let mut widen = 0.;
        if self.framing > 0. && i != UFO {
            let at = self.work.target(p, self.dir, self.heading);
            let delta = self
                .work
                .aim_body
                .unwrap_or_else(|| surface(world, &play.frost, at))
                - base
                - self.dir * self.altitude;
            // Automatic mode keeps the cab and the selected roof in frame.
            focus = (delta.reject_from_normalized(self.dir) * 0.43
                + self.dir * delta.dot(self.dir) * 0.34)
                .clamp_length_max(p.camera_m * 0.54)
                * self.framing;
            widen = (delta.length() * 0.57 + p.width_m * 0.17 - p.camera_m)
                .clamp(0., p.camera_m * 0.72)
                * self.framing;
        }
        let distance = if i == UFO {
            p.camera_m + self.altitude.min(p.work_altitude_m) * 0.78
        } else {
            p.camera_m + widen
        };
        let mut eye = base
            + focus
            + back * distance * pitch.cos()
            + self.dir * (self.altitude + distance * pitch.sin());
        let local_ground = surface(world, &play.frost, eye.normalize());
        if eye.length() < local_ground.length() + self.profiles.clearance_m {
            eye = local_ground + eye.normalize() * self.profiles.clearance_m;
        }
        let look = if i == UFO {
            base + self.dir * self.altitude * 0.60
        } else {
            base + focus
                + self.dir * (self.altitude * (0.78 + 0.12 * self.framing) + p.camera_m * 0.11)
                - back * p.camera_m * (0.31 - 0.18 * self.framing)
        };
        *camera = Transform::from_translation(pilot.frame.body_to_local(eye).as_vec3())
            .looking_at(pilot.frame.body_to_local(look).as_vec3(), Vec3::Y);
    }
}

/// Resolve the authored seat from this frame's chassis pose. Reading the
/// previous GlobalTransform here would shake when the streamed origin moves.
#[allow(clippy::type_complexity)]
pub(super) fn driver_view(
    f: Res<Fleet>,
    rigs: Query<(Entity, &Transform), (With<Rig>, Without<GlobalCamera>)>,
    nodes: Query<(&Name, &Transform, &ChildOf), (Without<Rig>, Without<GlobalCamera>)>,
    children: Query<&Children>,
    mut camera: Single<&mut Transform, (With<GlobalCamera>, Without<Rig>)>,
    mut cached: Local<Option<(Entity, Entity)>>,
    mut lens: Single<&mut Projection, With<GlobalCamera>>,
    mut original: Local<Option<f32>>,
) {
    let inside = f.driven && f.cockpit && !f.menu;
    if let Projection::Perspective(lens) = &mut **lens {
        if inside {
            original.get_or_insert(lens.fov);
            lens.fov = std::f32::consts::FRAC_PI_3;
        } else if let Some(old) = original.take() {
            lens.fov = old;
        }
    }
    if !inside || f.manual_roof() {
        return;
    }
    let Ok((root, pose)) = rigs.single() else {
        return;
    };
    let anchor = cached
        .filter(|(e, _)| *e == root)
        .map(|(_, a)| a)
        .or_else(|| {
            children
                .iter_descendants(root)
                .find(|e| nodes.get(*e).is_ok_and(|(n, _, _)| n.as_str() == "Camera"))
        });
    let Some(anchor) = anchor else { return };
    *cached = Some((root, anchor));
    let Ok((_, seat, parent)) = nodes.get(anchor) else {
        *cached = None;
        return;
    };
    let mut local = *seat;
    let mut at = parent.parent();
    while at != root {
        let Ok((_, joint, parent)) = nodes.get(at) else {
            break;
        };
        local = joint.mul_transform(local);
        at = parent.parent();
    }
    let seat = pose.mul_transform(local);
    **camera = Transform::from_translation(seat.translation).with_rotation(
        seat.rotation
            * Quat::from_rotation_y(-f.orbit as f32)
            * Quat::from_rotation_x(-f.tilt as f32 - 0.18),
    );
}
