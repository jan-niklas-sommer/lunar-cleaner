//! Manual camera, joint and visible shot share one sight. Auto suggestions
//! are never contacts. A consumed pulse is always ray-tested in the real
//! propagated scene against the same object and ground authorities as on foot.
use super::target::{Mount, Tracker};
use super::*;
use crate::{
    global_decor_render::DecorBodyPose,
    global_decor_stream::DecorId,
    global_object_frost::{
        GroundWitness, ObjectContactOutcome, ObjectFrostContact, ObjectFrostSite, ObjectSurface,
        VegetationFrostAttachment, active_geometry, resolve_object_contact,
    },
};
use bevy::{ecs::system::SystemState, mesh::VertexAttributeValues};

#[path = "trees.rs"]
mod trees;
#[path = "ufo_roofs.rs"]
mod ufo_roofs;

pub(super) fn install_own_vehicle(app: &mut App) {
    app.add_systems(PreUpdate, own_vehicle);
}
pub(super) fn install(app: &mut App) {
    // Movement advances the floating origin before the next scene propagation.
    // Rays must be expressed in the *published* geometry's frame.
    install_own_vehicle(app);
    app.add_systems(
        Update,
        dispatch
            .after(native_foot_dispatch)
            .before(GlobalStreamingRenderSet),
    );
}
// While seated, the tank and bonnet are part of the mount, never valid
// targets. Parked vehicles regain their normal on-foot occlusion.
fn own_vehicle(
    f: Option<Res<Fleet>>,
    roots: Query<Entity, With<Rig>>,
    children: Query<&Children>,
    mut meshes: Query<&mut SceneContactTag, With<Mesh3d>>,
) {
    let desired = if f.as_deref().is_none_or(|f|f.driven) {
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
    Object(ObjectFrostContact),
    End(DVec3),
}
impl Hit {
    fn point(self) -> DVec3 {
        match self {
            Self::Ground(v, _) | Self::End(v) => v,
            Self::Object(h) => h.live_body_point,
        }
    }
    fn normal(self) -> Option<DVec3> {
        match self {
            Self::Ground(_, n) => Some(n),
            Self::Object(h) => Some(h.body_normal),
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
        play: &dyn FleetAuthority,
        origin: DVec3,
        dir: DVec3,
        reach: f64,
    ) -> Result<Pick, String> {
        let ray = self
            .ray(origin, dir, reach)
            .ok_or("Ungültige Strahlrichtung")?;
        let limit = f64::from(ray.reach_m()).min(reach);
        if !crate::global_heat::heat_origin_clear(&self.view.terrain,play.frost(),SNOW_M,origin)?{
            return Ok(Pick{ray,witness:GroundWitness::Unknown,hit:Hit::End(origin)})
        }
        let ground = crate::global_heat::first_ground_contact_checked(
            &self.view.terrain,
            play.frost(),
            SNOW_M,
            origin,
            dir,
            limit,
            None,
        )?;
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
                if s.water==terrain::WaterKind::Lake{
                    if self.view.terrain.selected_planet_recipe().is_some(){
                        Hit::Ground(g.point,g.direction) // real selected lake frost normal
                    }else{Hit::End(g.point)}
                }else{Hit::Ground(g.point,s.normal)}
            }
            ObjectContactOutcome::Object(h)
                if matches!(
                    (h.site.id, h.site.surface),
                    (DecorId::Building(_), ObjectSurface::BuildingShell)
                        | (DecorId::Vegetation(_), ObjectSurface::VegetationSnow)
                ) && f64::from(h.distance_m) <= limit =>
            {
                Hit::Object(h)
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
    fn houses(&self) -> impl Iterator<Item = (DecorId, Entity, Entity)> + '_ {
        self.world
            .get_resource::<GlobalDecorBridge>()
            .into_iter()
            .flat_map(|bridge| {
                let decor = bridge.decor();
                decor.residents().filter_map(move |r| {
                    let id = r.id();
                    if !matches!(id, DecorId::Building(_)) {
                        return None;
                    }
                    let presence = decor.presence(id)?;
                    Some((id, presence.root, presence.active_frost?))
                })
            })
    }

    /// The published cap entities are not children of the tree scene.
    /// Join them by stable id and current source scene. Grasses, reeds and
    /// small ground cover must never postpone the vehicle's floor pass.
    fn crowns(&self, caps: &Query<(Entity, &VegetationFrostAttachment)>) -> Vec<Entity> {
        use crate::global_decor_stream::DecorAnchor;
        let Some(bridge) = self.world.get_resource::<GlobalDecorBridge>() else {
            return Vec::new();
        };
        let decor = bridge.decor();
        let trees: BTreeSet<_> = decor
            .residents()
            .filter_map(|r| match &r.anchor {
                DecorAnchor::Vegetation(a)
                    if matches!(
                        a.kind,
                        VegetationKind::Conifer | VegetationKind::Broadleaf | VegetationKind::Birch | VegetationKind::AridRock
                    ) =>
                {
                    Some(r.id())
                }
                _ => None,
            })
            .collect();
        caps.iter()
            .filter_map(|(e, cap)| {
                (cap.produced_frame == self.frame
                    && trees.contains(&cap.id)
                    && decor.presence(cap.id).and_then(|pres| pres.active_main)
                        == Some(cap.source_scene))
                .then_some(e)
            })
            .collect()
    }

    #[cfg(test)]
    fn pick_building(
        &self,
        play: &dyn FleetAuthority,
        p: &VehicleProfile,
        tracker: &mut Tracker,
        head: Mount,
        shot: Shot,
        sources: impl Iterator<Item = (DecorId, Entity, Entity)>,
    ) -> Option<ObjectFrostContact> {
        let points = self.building_points(play, p, tracker, head, sources);
        self.first_visible(play, p, tracker, head, shot, points)
    }

    #[cfg(test)]
    fn pick_tree(
        &self,
        play: &dyn FleetAuthority,
        p: &VehicleProfile,
        tracker: &mut Tracker,
        head: Mount,
        shot: Shot,
        caps: impl Iterator<Item = Entity>,
    ) -> Option<ObjectFrostContact> {
        let points = self.tree_points(play, p, head, tracker, caps);
        self.first_visible(play, p, tracker, head, shot, points)
    }

    fn building_points(
        &self,
        play: &dyn FleetAuthority,
        p: &VehicleProfile,
        tracker: &Tracker,
        head: Mount,
        sources: impl Iterator<Item = (DecorId, Entity, Entity)>,
    ) -> Vec<(DecorId, DVec3)> {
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
                    if !play.object_marks().coverage_at(&site).is_some_and(|v| v > 0.) {
                        continue;
                    }
                    candidates.push((id, point));
                }
            }
        }
        candidates
    }

    fn first_visible(
        &self,
        play: &dyn FleetAuthority,
        p: &VehicleProfile,
        tracker: &mut Tracker,
        head: Mount,
        shot: Shot,
        points: Vec<(DecorId, DVec3)>,
    ) -> Option<ObjectFrostContact> {
        let band = (p.width_m * 0.5).atan2(p.aim_m);
        let mut candidates: Vec<_> = points
            .into_iter()
            .map(|(id, point)| {
                let delta = point - head.pivot;
                let yaw = delta
                    .dot(shot.heading.cross(shot.dir))
                    .atan2(delta.dot(shot.heading));
                let turn = wrap_yaw(yaw - shot.yaw).abs();
                let rise = delta
                    .dot(shot.dir)
                    .atan2(delta.reject_from_normalized(shot.dir).length());
                let cost = turn - rise + band * (delta.length() / p.aim_m);
                let other = tracker.preferred_object.is_some_and(|last| last != id);
                (other, cost, point, id)
            })
            .collect();
        candidates.sort_unstable_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.total_cmp(&b.1))
                .then_with(|| a.3.cmp(&b.3))
                .then_with(|| a.2.x.total_cmp(&b.2.x))
                .then_with(|| a.2.z.total_cmp(&b.2.z))
        });
        // Give every house and tree a first look before trying additional
        // samples behind the same obstruction. Bound work per scan, not
        // the total number of objects visible to the sensor.
        let mut seen = BTreeSet::new();
        let mut rest = Vec::new();
        candidates.retain(|c| {
            if seen.insert(c.3) {
                true
            } else {
                rest.push(*c);
                false
            }
        });
        candidates.extend(rest);
        let start = std::mem::take(&mut tracker.object_cursor);
        let start = if start < candidates.len() { start } else { 0 };
        let mut tested = Vec::<DVec3>::new();
        for (index, (_, _, q, _)) in candidates.into_iter().enumerate().skip(start) {
            if tested
                .iter()
                .any(|a| a.distance_squared(q) < p.front_y_m.powi(2))
            {
                continue;
            }
            if tested.len() == 5 {
                tracker.object_cursor = index;
                break;
            }
            tested.push(q);
            let d = q - head.pivot;
            let Ok(pick) = self.trace(play, head.pivot, d.normalize(), d.length() + SNOW_M) else {
                continue;
            };
            if let Hit::Object(h) = pick.hit
                && seen.contains(&h.site.id)
                && head.within(p, h.live_body_point)
                && play
                    .object_marks()
                    .coverage_at(&h.site)
                    .is_some_and(|v| v > 0.)
                && !tracker.skip(h.live_body_point, p)
            {
                return Some(h);
            }
        }
        None
    }

    fn fresh_goal(play: &dyn FleetAuthority, tracker: &Tracker) -> bool {
        if let Some(site) = tracker.site {
            play.object_marks().coverage_at(&site).is_some_and(|v| v > 0.)
        } else {
            tracker
                .goal
                .and_then(|q| play.frost().frost_at(q.normalize()))
                .is_some_and(|f| f > 0)
        }
    }

    fn seek(
        &self,
        play: &dyn FleetAuthority,
        profiles: &FleetProfiles,
        p: &VehicleProfile,
        tracker: &mut Tracker,
        head: Mount,
        shot: Shot,
        trees: impl Iterator<Item = Entity>,
    ) {
        // Keep a productive elevated patch. A ground patch is interruptible:
        // recheck newly streamed roofs and tree crowns during the whole slew.
        if let Some(q) = tracker.goal {
            if !head.within(p, q) || !Self::fresh_goal(play, tracker) {
                tracker.finish(profiles);
                return;
            }
            tracker.follow(head, shot.dir, shot.heading);
            if tracker.scan_in > 0. {
                return;
            }
            if let Some(site) = tracker.site {
                tracker.begin(head, p, profiles);
                let d = q - head.pivot;
                if !matches!(
                    self.trace(play, head.pivot, d.normalize(), d.length() + SNOW_M),
                    Ok(Pick {hit:Hit::Object(h),..}) if h.site.id == site.id
                ) {
                    tracker.reject(profiles);
                }
                return;
            }
        }
        if tracker.scan_in > 0. {
            return;
        }
        tracker.begin(head, p, profiles);
        let mut points = self.building_points(play, p, tracker, head, self.houses());
        points.extend(self.tree_points(play, p, head, tracker, trees));
        if let Some(hit) = self.first_visible(play, p, tracker, head, shot, points) {
            tracker.select(Some(hit.live_body_point), Some(hit.site), head, shot);
            return;
        }
        // A bounded scan may still have untested patches behind a blocked
        // group. Don't start a floor pass until the search has run to the end.
        if tracker.object_cursor != 0 && !tracker.ground_ready {
            tracker.sweeping = true;
            return;
        }
        if tracker.goal.is_some() {
            return;
        }
        let goal = tracker.ground(p, head, shot, |dir| {
            if play.frost().frost_at(dir)? == 0 {
                return None;
            }
            let s = self.view.terrain.sample(dir)?;
            if s.water==terrain::WaterKind::Lake{
                if self.view.terrain.selected_planet_recipe().is_none(){return None}
                let base=self.view.terrain.frost_support_radius_m(dir)?;
                Some(dir*(base+SNOW_M*f64::from(play.frost().frost_at(dir)?)/255.))
            }else{Some(drive::surface(self.view,play.frost(),dir))}
        });
        tracker.select(goal, None, head, shot);
    }

    fn emit(
        &self,
        play: &mut dyn FleetAuthority,
        stream: &GlobalStreamRender,
        pick: Pick,
        front: bool,
        radius: f64,
        limit: f64,
    ) -> Result<Option<Contact>, String> {
        match pick.hit {
            Hit::Ground(point, _) => ground(play, stream, front, point.normalize(), radius, limit),
            Hit::Object(h) => {
                // A dried roof is still an occluder. Never fall through to
                // the terrain, pay the wallet or fabricate an impact cloud.
                if !play
                    .object_marks()
                    .coverage_at(&h.site)
                    .is_some_and(|v| v > 0.)
                {
                    return Ok(None);
                }
                let mark = play.accept_object(self.world, self.scene, self.frame,
                    pick.ray, pick.witness, radius as f32, limit)?;
                if !mark.changed {
                    return Ok(None);
                }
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
        play: &dyn FleetAuthority,
        p: &VehicleProfile,
        head: Mount,
        shot: Shot,
    ) -> Result<Pick, String> {
        self.trace(play, head.pivot, head.axis(p, shot), p.aim_m)
    }

    fn front(
        &self,
        play: &dyn FleetAuthority,
        p: &VehicleProfile,
        head: Mount,
        shot: Shot,
    ) -> Result<Pick, String> {
        let dir = step_dir(shot.dir, shot.heading, p.front_lead_m - p.front_z_m);
        let d = drive::surface(self.view, play.frost(), dir) - head.front;
        self.trace(play, head.front, d.normalize(), d.length() + SNOW_M)
    }

    /// One pulse for the entire footprint. The central column can spend a
    /// ground share only if it actually reaches terrain. A side roof is a
    /// separate vertical line, never a second money or energy transaction.
    fn saucer_pulse(
        &self,
        play: &mut dyn FleetAuthority,
        stream: &GlobalStreamRender,
        work: &mut Work,
        profiles: &FleetProfiles,
        at: Shot,
        lens: DVec3,
        mut roofs: Vec<Pick>,
    ) -> Result<(), String> {
        let p = &profiles.tiers[UFO];
        let ground = drive::surface(self.view, play.frost(), at.dir);
        let reach = lens.distance(ground) + SNOW_M;
        let axis = self.trace(play, lens, -at.dir, reach)?;
        work.aim_body = match axis.hit {
            Hit::Object(h) => Some(h.live_body_point),
            Hit::End(point) if point.distance(lens) < ground.distance(lens) => Some(point),
            _ => None,
        };
        work.aim_normal = axis.hit.normal();
        let snowy = |h: &ObjectFrostContact| {
            play.object_marks()
                .coverage_at(&h.site)
                .is_some_and(|x| x > 0.)
        };
        roofs.retain(|q| matches!(q.hit, Hit::Object(h) if snowy(&h)));
        // A direct hit wins over the lateral sample of the same building.
        // On the next pass a different, still covered part can be selected.
        if let Hit::Object(h) = axis.hit
            && snowy(&h)
        {
            roofs.retain(|q| !matches!(q.hit,Hit::Object(k) if k.site.id == h.site.id));
            roofs.push(axis);
        }
        let terrain = matches!(axis.hit, Hit::Ground(..));
        let shares = roofs.len() + usize::from(terrain);
        let mut elevated = Vec::with_capacity(roofs.len());
        work.pulse(
            p,
            at.dir,
            at.heading,
            profiles.pulse_s,
            |_, _, radius, budget| {
                if shares == 0 {
                    return Ok(None);
                }
                let share = budget / shares as f64;
                for &pick in &roofs {
                    // Clip a peripheral patch to the column's outer rim. Contact
                    // growth uses the same canonical object mark as hand tools.
                    let offset = (pick.hit.point() - lens)
                        .reject_from_normalized(at.dir)
                        .length();
                    let spread = radius - offset;
                    if spread > 0. {
                        let area = share.min(std::f64::consts::PI * spread * spread);
                        if let Some(hit) = self.emit(play, stream, pick, false, spread, area)? {
                            elevated.push(hit);
                        }
                    }
                }
                if terrain {
                    self.emit(play, stream, axis, false, radius, share)
                } else {
                    Ok(None)
                }
            },
        )?;
        work.contacts.extend(elevated);
        Ok(())
    }

    fn update(
        &self,
        f: &mut Fleet,
        play: &mut dyn FleetAuthority,
        stream: &GlobalStreamRender,
        frame: LocalFrame,
        caps: &Query<(Entity, &'static VegetationFrostAttachment)>,
    ) -> Result<(), String> {
        let i = f.index.unwrap();
        let p = &f.profiles.tiers[i];
        let shot = f.work.shot(f.dir, f.heading);
        let head = if i == UFO {
            let time = self.world.resource::<Time>().elapsed_secs();
            Mount::from_pose(p, frame, f.pose(self.view, frame, play.frost(), time))
        } else {
            Mount::new(f, self.view, frame, play.frost())
        };
        if i != UFO && f.work.mode == Mode::Auto {
            let trees = if f.work.tracker.site.is_none() && f.work.tracker.scan_in <= 0. {
                self.crowns(caps)
            } else {
                Vec::new()
            };
            self.seek(
                play,
                &f.profiles,
                p,
                &mut f.work.tracker,
                head,
                shot,
                trees.into_iter(),
            );
        }
        let mut current = None;
        let mut fixed = None;
        let mut pending = std::mem::take(&mut f.work.pending);
        for at in pending.drain(..) {
            let mount = head.at(at, f.dir, f.heading,self.view.terrain.radius_m());
            if i == UFO {
                let lens = mount.pivot;
                let roofs = self.ufo_roofs(play, lens, p.width_m * 0.5);
                self.saucer_pulse(play, stream, &mut f.work, &f.profiles, at, lens, roofs)?;
            } else {
                let auto = f.work.mode == Mode::Auto;
                let ground_ready = !auto || f.work.tracker.ground_ready;
                let locked = f.work.tracker.site.map(|s| s.id);
                let allowed = !auto || f.work.tracker.can_emit(at, &f.profiles);
                let mut fired = false;
                f.work.pulse(
                    p,
                    at.dir,
                    at.heading,
                    f.profiles.pulse_s,
                    |front, _, radius, limit| {
                        if front && !ground_ready || !front && !allowed {
                            return Ok(None);
                        }
                        let pick = if front {
                            self.front(play, p, mount, at)?
                        } else {
                            self.roof(play, p, mount, at)?
                        };
                        if at.dir == shot.dir && at.heading == shot.heading {
                            if front {
                                fixed = Some(pick.hit.point());
                            } else if at.yaw == shot.yaw && at.pitch == shot.pitch {
                                current = Some(pick.hit);
                            }
                        }
                        // A shot through a gap in a crown may hit the floor
                        // before the damped head is exactly aligned. Never
                        // give that floor any heat while tracking an object.
                        if auto
                            && let Some(id) = locked
                            && !matches!(pick.hit, Hit::Object(h) if h.site.id==id)
                        {
                            return Ok(None);
                        }
                        let result = self.emit(play, stream, pick, front, radius, limit)?;
                        if !front {
                            fired = result.is_some();
                        }
                        Ok(result)
                    },
                )?;
                if auto && allowed {
                    if !Self::fresh_goal(play, &f.work.tracker) {
                        f.work.tracker.finish(&f.profiles);
                    } else if !fired && f.work.tracker.aligned(at) {
                        f.work.tracker.reject(&f.profiles);
                    }
                }
            }
            if f.work.contacts.is_empty() {
                play.notice_no_change();
            }
            f.measured += f.work.last_m2;
        }
        f.work.pending = pending;
        if i == UFO {
            if !f.work.active {
                f.work.aim_body = None;
                f.work.aim_normal = None;
            } else if let Some(foot) = f.work.aim_body {
                f.work.aim_body = Some(shot.dir * foot.length());
            }
            f.finish_receipts();
            return Ok(());
        }
        let hit = match current {
            Some(hit) => hit,
            // No invisible ray tests during a long turn. The joint follows
            // the damped axis. A fresh ray is mandatory before every pulse.
            None if f.work.mode == Mode::Auto
                && !f.work.tracker.can_emit(shot, &f.profiles)
                && !f.work.contacts.iter().any(|h| !h.front && h.area > 0.) =>
            {
                Hit::End(head.pivot + head.axis(p, shot) * p.aim_m)
            }
            None => self.roof(play, p, head, shot)?.hit,
        };
        f.work.aim_body = Some(hit.point());
        f.work.aim_normal = hit.normal();
        f.work.front_body =
            if f.work.active && (f.work.mode != Mode::Auto || f.work.tracker.ground_ready) {
                Some(match fixed {
                    Some(point) => point,
                    None => self.front(play, p, head, shot)?.hit.point(),
                })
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
    play: &mut dyn FleetAuthority,
    stream: &GlobalStreamRender,
    front: bool,
    at: DVec3,
    radius: f64,
    limit: f64,
) -> Result<Option<Contact>, String> {
    let area = play.accept_ground(stream, GroundDisc { direction: at, radius_m: radius, budget_m2: limit })?;
    if !area.is_finite() || area < 0. || area > limit + (limit.abs() * 1e-10).max(1e-10) {
        play.notice_fault("Ungültiger Fahrzeug-Flächenbeleg");
        return Err("Ungültiger Fahrzeug-Flächenbeleg".into());
    }
    Ok((area > 0.).then_some(Contact { dir: at, area, front, radius, ..default() }))
}

/// Real shared scene evaluation used by both the legacy dispatch and a
/// future typed owner. No extra physics, timer, frost or camera is allocated.
pub(super) fn dispatch_authority(
    f: &mut Fleet, play: &mut dyn FleetAuthority, world: &World,
    scene: &SceneContactQuery<'_, '_>, published: LocalFrame, frame: LocalFrame,
    caps: &Query<(Entity, &'static VegetationFrostAttachment)>,
) -> Result<(), String> {
    if !f.driven || f.menu || f.index.is_none_or(|i| !f.profiles.tiers[i].can_heat())
        || !f.ready || f.work.mode == Mode::Off || play.fatal_visual() || !play.snow_ready() {
        f.work.stop();
        return Ok(());
    }
    let view = world.resource::<WorldView>();
    if play.frost().face_resolution() != f.profiles.face_resolution
        || play.frost().radius_m().to_bits() != view.terrain.radius_m().to_bits() {
        f.work.stop();
        return Err("Fahrzeugprofil passt nicht zur aktiven Schneedecke".into());
    }
    let query = Scene { world, scene, frame: published, view };
    let result = query.update(f, play, world.resource::<GlobalStreamRender>(), frame, caps);
    if result.is_err() { f.work.stop(); }
    result
}

fn dispatch(
    world: &mut World,
    contacts: &mut SystemState<(
        SceneContactQuery,
        Query<(Entity, &'static VegetationFrostAttachment)>,
    )>,
) {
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
                let (scene, caps) = contacts.get(world).expect("Fahrzeug-Sichtprüfung");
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
                query.update(
                    f,
                    &mut *play,
                    world.resource::<GlobalStreamRender>(),
                    frame,
                    &caps,
                )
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
                let t = f.gun_view(world.resource::<WorldView>(), frame, play.frost());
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

#[cfg(test)]
#[path = "trees_test.rs"]
mod tree_tests;
