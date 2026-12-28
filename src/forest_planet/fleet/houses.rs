//! The camera, joint and visible shot share one sight. Auto suggestions
//! are never contacts. A consumed pulse is always ray-tested in the real
//! propagated scene against the same object and ground authorities as on foot.
use super::target::{Mount, Tracker};
use super::*;
use crate::{
    global_decor_render::DecorBodyPose,
    global_decor_stream::DecorId,
    global_object_frost::{
        GroundWitness, ObjectContactOutcome, ObjectFrostContact, ObjectFrostSite, ObjectSurface,
        active_geometry, resolve_object_contact,
    },
};
use bevy::{ecs::system::SystemState, mesh::VertexAttributeValues};

pub(super) fn install(app: &mut App) {
    // Movement advances the floating origin before the next scene propagation.
    // Rays must be expressed in the *published* geometry's frame.
    app.add_systems(PreUpdate, own_vehicle).add_systems(
        Update,
        dispatch
            .after(native_foot_dispatch)
            .before(GlobalStreamingRenderSet),
    );
}
// While seated, the tank and bonnet are part of the mount, never valid
// targets. Parked vehicles regain their normal on-foot occlusion.
fn own_vehicle(
    f: Res<Fleet>,
    roots: Query<Entity, With<Rig>>,
    children: Query<&Children>,
    mut meshes: Query<&mut SceneContactTag, With<Mesh3d>>,
) {
    let desired = if f.driven {
        SceneContactTag::Ignore
    } else {
        SceneContactTag::SolidBlocker
    };
    for root in &roots {
        for e in children.iter_descendants(root) {
            if let Ok(mut tag) = meshes.get_mut(e) {
                tag.set_if_neq(desired);
            }
        }
    }
}

struct Scene<'a, 'w, 's> {
    world: &'a World,
    scene: &'a SceneContactQuery<'w, 's>,
    frame: LocalFrame,
    view: &'a WorldView,
}
#[derive(Clone, Copy, Debug)]
enum Hit {
    Ground(DVec3, DVec3),
    Building(ObjectFrostContact),
    End(DVec3),
}
impl Hit {
    fn point(self) -> DVec3 {
        match self {
            Self::Ground(v, _) | Self::End(v) => v,
            Self::Building(h) => h.live_body_point,
        }
    }
    fn normal(self) -> Option<DVec3> {
        match self {
            Self::Ground(_, n) => Some(n),
            Self::Building(h) => Some(h.body_normal),
            Self::End(_) => None,
        }
    }
}
#[derive(Clone, Copy)]
struct Pick {
    ray: AimRay,
    witness: GroundWitness,
    hit: Hit,
}
impl Scene<'_, '_, '_> {
    fn ray(&self, origin: DVec3, dir: DVec3, reach: f64) -> Option<AimRay> {
        AimRay::new(
            self.frame.body_to_local(origin).as_vec3(),
            self.frame.vector_to_local(dir).as_vec3(),
            reach as f32,
        )
    }

    fn trace(
        &self,
        play: &GlobePlay,
        origin: DVec3,
        dir: DVec3,
        reach: f64,
    ) -> Result<Pick, String> {
        let ray = self
            .ray(origin, dir, reach)
            .ok_or("Ungültige Strahlrichtung")?;
        let limit = f64::from(ray.reach_m()).min(reach);
        let ground = crate::global_heat::first_ground_contact(
            &self.view.terrain,
            &play.frost,
            SNOW_M,
            origin,
            dir,
            limit,
            None,
        );
        let witness = ground.map_or(GroundWitness::Miss, |g| GroundWitness::Hit {
            distance_m: g.distance_m,
            body_point: g.point,
        });
        let result = resolve_object_contact(self.world, self.scene, self.frame, ray, witness)
            .map_err(|e| format!("Sichtprüfung am Fahrzeug: {e:?}"))?;
        let hit = match result {
            ObjectContactOutcome::GroundFirst => {
                let g = ground.ok_or("Bodenkontakt fehlt")?;
                let s = self
                    .view
                    .terrain
                    .sample(g.direction)
                    .ok_or("Bodenprobe fehlt")?;
                if s.water == terrain::WaterKind::Lake {
                    Hit::End(g.point)
                } else {
                    Hit::Ground(g.point, s.normal)
                }
            }
            ObjectContactOutcome::Object(h)
                if matches!(h.site.id, DecorId::Building(_))
                    && h.site.surface == ObjectSurface::BuildingShell
                    && f64::from(h.distance_m) <= limit =>
            {
                Hit::Building(h)
            }
            ObjectContactOutcome::Object(h) => Hit::End(h.live_body_point),
            ObjectContactOutcome::SolidBlocked { distance_m } => {
                Hit::End(origin + dir * f64::from(distance_m))
            }
            ObjectContactOutcome::Miss => Hit::End(origin + dir * limit),
        };
        Ok(Pick { ray, witness, hit })
    }

    /// Take bounded samples of active building shell triangles. The model
    /// transform and mark coordinate survive a terrain origin change. Never
    /// infer snow from model names, a ground grid or an arbitrary house centre.
    fn building(
        &self,
        play: &GlobePlay,
        p: &VehicleProfile,
        tracker: &mut Tracker,
        head: Mount,
        shot: Shot,
    ) -> Option<DVec3> {
        let decor = self.world.get_resource::<GlobalDecorBridge>()?.decor();
        let sources = decor.residents().filter_map(|r| {
            let id = r.id();
            if !matches!(id, DecorId::Building(_)) {
                return None;
            }
            let presence = decor.presence(id)?;
            Some((id, presence.root, presence.active_frost?))
        });
        self.pick_building(play, p, tracker, head, shot, sources)
    }

    fn pick_building(
        &self,
        play: &GlobePlay,
        p: &VehicleProfile,
        tracker: &mut Tracker,
        head: Mount,
        shot: Shot,
        sources: impl Iterator<Item = (DecorId, Entity, Entity)>,
    ) -> Option<DVec3> {
        let meshes = self.world.resource::<Assets<Mesh>>();
        let mut candidates = Vec::new();
        let mut nodes = Vec::new();
        for (id, building, root) in sources {
            let Some(pose) = self.world.get::<DecorBodyPose>(building) else {
                continue;
            };
            nodes.push(root);
            while let Some(e) = nodes.pop() {
                if let Some(children) = self.world.get::<Children>(e) {
                    nodes.extend(children.iter());
                }
                let Some(handle) = self.world.get::<Mesh3d>(e) else {
                    continue;
                };
                if !matches!(
                    self.world.get::<SceneContactTag>(e),
                    Some(SceneContactTag::SnowSurface(_) | SceneContactTag::ShaderVertexAlpha(_))
                ) {
                    continue;
                }
                if active_geometry(self.world, e).is_err() {
                    continue;
                }
                let Some(tr) = self.world.get::<GlobalTransform>(e) else {
                    continue;
                };
                let Some(mesh) = meshes.get(&handle.0) else {
                    continue;
                };
                let Ok(VertexAttributeValues::Float32x3(vertices)) =
                    mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)
                else {
                    continue;
                };
                let Ok(indices) = mesh.try_indices_option() else {
                    continue;
                };
                let n = indices.map_or(vertices.len(), |i| i.len()) / 3;
                let stride = n.div_ceil(96).max(1);
                // One sample per spatial patch is enough for the subsequent,
                // exact line-of-sight query, including thin icicle primitives.
                for t in (0..n).step_by(stride) {
                    let vertex = |j: usize| -> Option<Vec3> {
                        let k = match indices {
                            None => j,
                            Some(bevy::mesh::Indices::U16(idx)) => *idx.get(j)? as usize,
                            Some(bevy::mesh::Indices::U32(idx)) => *idx.get(j)? as usize,
                        };
                        vertices.get(k).copied().map(Vec3::from_array)
                    };
                    let (Some(a), Some(b), Some(c)) =
                        (vertex(t * 3), vertex(t * 3 + 1), vertex(t * 3 + 2))
                    else {
                        continue;
                    };
                    let center = tr.transform_point((a + b + c) / 3.);
                    let point = self.frame.local_to_body(center.as_dvec3());
                    if !head.within(p, point) || tracker.skip(point, p) {
                        continue;
                    }
                    let d = point - pose.origin;
                    let coord = DVec3::new(d.dot(pose.x), d.dot(pose.y), d.dot(pose.z));
                    let site = ObjectFrostSite {
                        id,
                        surface: ObjectSurface::BuildingShell,
                        body_point: point,
                        object_point_m: coord.as_vec3(),
                        model_point: coord / pose.scale.as_dvec3(),
                    };
                    if !play.object_marks.coverage_at(&site).is_some_and(|v| v > 0.) {
                        continue;
                    }
                    let delta = point - head.pivot;
                    let yaw = delta
                        .dot(shot.heading.cross(shot.dir))
                        .atan2(delta.dot(shot.heading));
                    let turn = wrap_yaw(yaw - shot.yaw).abs();
                    let cost = delta.length() / p.aim_m + turn / std::f64::consts::PI
                        - coord.y / p.aux_y_m;
                    candidates.push((cost, point));
                }
            }
        }
        candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        // Resume past a blocked cluster on the next scan. A chimney, tree
        // or ridge can occlude all early samples of the highest roof.
        let start = std::mem::take(&mut tracker.house_cursor);
        let start = if start < candidates.len() { start } else { 0 };
        let mut tested = Vec::<DVec3>::new();
        for (index, (_, q)) in candidates.into_iter().enumerate().skip(start) {
            if tested
                .iter()
                .any(|a| a.distance_squared(q) < p.front_y_m.powi(2))
            {
                continue;
            }
            if tested.len() == 5 {
                tracker.house_cursor = index;
                break;
            }
            tested.push(q);
            let d = q - head.pivot;
            let Ok(pick) = self.trace(play, head.pivot, d.normalize(), p.aim_m) else {
                continue;
            };
            if let Hit::Building(h) = pick.hit
                && play
                    .object_marks
                    .coverage_at(&h.site)
                    .is_some_and(|v| v > 0.)
                && !tracker.skip(h.live_body_point, p)
            {
                return Some(h.live_body_point);
            }
        }
        None
    }

    fn seek(
        &self,
        play: &GlobePlay,
        profiles: &FleetProfiles,
        p: &VehicleProfile,
        tracker: &mut Tracker,
        head: Mount,
        shot: Shot,
    ) {
        if tracker.scan_in <= 0. {
            tracker.begin(head, p, profiles);
            let house = self.building(play, p, tracker, head, shot);
            let goal = house.or_else(|| {
                tracker.ground(p, head, shot, |dir| {
                    if play.frost.frost_at(dir)? == 0 {
                        return None;
                    }
                    let s = self.view.terrain.sample(dir)?;
                    (s.water != terrain::WaterKind::Lake)
                        .then(|| drive::surface(self.view, &play.frost, dir))
                })
            });
            tracker.select(goal, house.is_some(), head, shot, p);
        } else {
            tracker.follow(head, shot.dir, shot.heading);
        }
    }

    fn emit(
        &self,
        play: &mut GlobePlay,
        stream: &GlobalStreamRender,
        pick: Pick,
        front: bool,
        radius: f64,
        limit: f64,
    ) -> Result<Option<Contact>, String> {
        match pick.hit {
            Hit::Ground(point, _) => ground(play, stream, front, point.normalize(), radius, limit),
            Hit::Building(h) => {
                // A dried roof is still an occluder. Never fall through to
                // the terrain, pay the wallet or fabricate an impact cloud.
                if !play
                    .object_marks
                    .coverage_at(&h.site)
                    .is_some_and(|v| v > 0.)
                {
                    return Ok(None);
                }
                let mark = play
                    .object_marks
                    .confirm_reachable(
                        self.world,
                        self.scene,
                        self.frame,
                        pick.ray,
                        pick.witness,
                        radius as f32,
                        limit,
                    )
                    .map_err(|e| format!("Gebäudekontakt: {e:?}"))?;
                if !mark.changed {
                    return Ok(None);
                }
                play.visual_change_sequence = play.visual_change_sequence.saturating_add(1);
                let ObjectContactOutcome::Object(real) = mark.outcome else {
                    return Ok(None);
                };
                Ok(Some(Contact {
                    front,
                    dir: real.live_body_point.normalize(),
                    area: limit,
                    radius,
                    body: Some(real.live_body_point),
                    normal: Some(real.body_normal),
                }))
            }
            Hit::End(_) => Ok(None),
        }
    }

    fn roof(
        &self,
        play: &GlobePlay,
        p: &VehicleProfile,
        head: Mount,
        shot: Shot,
    ) -> Result<Pick, String> {
        self.trace(play, head.pivot, head.axis(p, shot), p.aim_m)
    }

    fn front(
        &self,
        play: &GlobePlay,
        p: &VehicleProfile,
        head: Mount,
        shot: Shot,
    ) -> Result<Pick, String> {
        let dir = step_dir(shot.dir, shot.heading, p.front_lead_m - p.front_z_m);
        let d = drive::surface(self.view, &play.frost, dir) - head.front;
        self.trace(play, head.front, d.normalize(), d.length() + SNOW_M)
    }

    fn update(
        &self,
        f: &mut Fleet,
        play: &mut GlobePlay,
        stream: &GlobalStreamRender,
        frame: LocalFrame,
    ) -> Result<(), String> {
        let i = f.index.unwrap();
        let p = &f.profiles.tiers[i];
        let shot = f.work.shot(f.dir, f.heading);
        let head = Mount::new(f, self.view, frame, &play.frost);
        if i != UFO && f.work.mode == Mode::Auto {
            self.seek(play, &f.profiles, p, &mut f.work.tracker, head, shot);
        }
        let mut current = None;
        let mut pending = std::mem::take(&mut f.work.pending);
        for at in pending.drain(..) {
            let mount = head.at(at, f.dir, f.heading);
            let mut fired = false;
            f.work.pulse(
                p,
                at.dir,
                at.heading,
                f.profiles.pulse_s,
                |front, dir, radius, limit| {
                    if i == UFO {
                        if self
                            .view
                            .terrain
                            .sample(dir)
                            .is_none_or(|s| s.water == terrain::WaterKind::Lake)
                        {
                            return Ok(None);
                        }
                        return ground(play, stream, false, dir, radius, limit);
                    }
                    let pick = if front {
                        self.front(play, p, mount, at)?
                    } else {
                        self.roof(play, p, mount, at)?
                    };
                    if !front && at.dir == shot.dir && at.yaw == shot.yaw && at.pitch == shot.pitch
                    {
                        current = Some(pick.hit);
                    }
                    let result = self.emit(play, stream, pick, front, radius, limit)?;
                    if !front {
                        fired = result.is_some();
                    }
                    Ok(result)
                },
            )?;
            if f.work.contacts.is_empty() {
                play.zero_receipts += 1;
            }
            f.measured += f.work.last_m2;
            if f.work.mode == Mode::Auto && f.work.tracker.aligned(at) {
                if !fired {
                    f.work.tracker.reject();
                } else if f.work.tracker.building {
                    f.work.tracker.scan_in = 0.;
                }
            }
        }
        f.work.pending = pending;
        if i == UFO {
            f.finish_receipts();
            return Ok(());
        }
        let hit = match current {
            Some(hit) => hit,
            None => self.roof(play, p, head, shot)?.hit,
        };
        f.work.aim_body = Some(hit.point());
        f.work.aim_normal = hit.normal();
        f.work.front_body = if f.work.active {
            Some(self.front(play, p, head, shot)?.hit.point())
        } else {
            None
        };
        if f.manual_roof() && !f.cockpit {
            let horizontal = target::bearing(shot.dir, shot.heading, shot.yaw);
            let offset = -horizontal + shot.dir * (0.18 + (-shot.pitch).max(0.).tan());
            let ray = self.ray(head.pivot, offset.normalize(), offset.length() * p.camera_m);
            f.work.tracker.camera_clearance = ray
                .and_then(|r| self.scene.collect(r).ok())
                .and_then(|hits| {
                    hits.into_iter()
                        .map(|h| h.distance_m as f64)
                        .min_by(f64::total_cmp)
                })
                .map(|d| ((d - f.profiles.clearance_m) / offset.length()).max(0.));
        }
        f.finish_receipts();
        Ok(())
    }
}

fn ground(
    play: &mut GlobePlay,
    stream: &GlobalStreamRender,
    front: bool,
    at: DVec3,
    radius: f64,
    limit: f64,
) -> Result<Option<Contact>, String> {
    let Some((hit, delta, before)) =
        ground_disc(&mut play.frost, &mut play.economy, front, at, radius, limit)?
    else {
        return Ok(None);
    };
    play.total_receipts += 1;
    play.visual_change_sequence = play.visual_change_sequence.saturating_add(1);
    if let Err(e) = play.notice_vehicle_delta(&delta, &before, stream) {
        play.fatal_visual = true;
        return Err(e);
    }
    Ok(Some(hit))
}

fn dispatch(world: &mut World, contacts: &mut SystemState<SceneContactQuery>) {
    if !world.resource::<Fleet>().driven {
        return;
    }
    world.resource_scope(|world, mut fleet: Mut<Fleet>| {
        let f = &mut *fleet;
        let Some(i) = f.index else { return };
        if f.menu || f.work.mode == Mode::Off || !f.profiles.tiers[i].can_heat() || !f.ready {
            return;
        }
        world.resource_scope(|world, mut play: Mut<GlobePlay>| {
            let frame = world.resource::<Pilot>().frame;
            let result = {
                let scene = contacts.get(world).expect("Fahrzeug-Sichtprüfung");
                let Some(published) = play.object_scene_frame else {
                    f.work.stop();
                    return;
                };
                let query = Scene {
                    world,
                    scene: &scene,
                    frame: published,
                    view: world.resource::<WorldView>(),
                };
                query.update(f, &mut play, world.resource::<GlobalStreamRender>(), frame)
            };
            if let Err(e) = result {
                // Incomplete scene evidence must never heat the floor behind
                // a missing or changing surface. No queued pulse is replayed.
                f.work.stop();
                if f.msg != e {
                    warn!("{e}");
                    f.msg = e;
                }
                return;
            }
            if f.manual_roof() {
                let t = f.gun_view(world.resource::<WorldView>(), frame, &play.frost);
                let mut cameras = world.query_filtered::<&mut Transform, With<GlobalCamera>>();
                if let Ok(mut camera) = cameras.single_mut(world) {
                    *camera = t;
                }
            }
        });
    });
}

#[cfg(test)]
#[path = "houses_test.rs"]
mod tests;
