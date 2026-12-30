//! Optional camera notebook for paid Compact Solo and the native V12 host.
//! No input, save, entity, contact, mark, currency or playback writes.
//! PLAN is a possible sightline. Only actual dispatch can produce a HIT.
use super::*;
use std::sync::{Mutex, OnceLock};
use global_object_frost::{ObjectContactOutcome, ObjectSurface};

static AT: OnceLock<u64> = OnceLock::new();
static BASE: OnceLock<Origin> = OnceLock::new();
static FOLLOW: Mutex<Vec<(Entity, u64)>> = Mutex::new(Vec::new());
fn due() -> u64 { *AT.get_or_init(|| number("TRAUFE", 0)) }

struct Origin {
    base: DVec3,
    axes: [DVec3; 3],
}
impl Origin {
    fn read(&self, x: DVec3) -> DVec3 {
        let d = x - self.base;
        DVec3::new(d.dot(self.axes[0]), d.dot(self.axes[1]), d.dot(self.axes[2]))
    }
    fn xyz(&self, x: DVec3) -> String {
        let p = self.read(x);
        format!("{:.6},{:.6},{:.6}", p.x, p.y, p.z)
    }
}
const LABELS: [&str; 4] = ["eave", "roof", "tree_ice", "cap"];

fn classify(w: &World, e: Entity) -> Option<(usize, String)> {
    let g = global_object_frost::active_geometry(w, e).ok()?;
    match g.surface {
        ObjectSurface::VegetationSnow => {
            if let Some(tree) = w.get::<global_vegetation_icicles::GlobalTreeIcicle>(e) {
                Some((2, format!("branch-{}", tree.index)))
            } else if w.get::<global_object_frost::VegetationFrostAttachment>(e).is_some() {
                Some((3, "plant-snow".into()))
            } else { None }
        }
        ObjectSurface::BuildingShell => {
            let mut node = e;
            for _ in 0..64 {
                if node == g.scene { break; }
                if let Some(n) = w.get::<Name>(node).map(Name::as_str) {
                    if n.starts_with("Eiszapfen_") { return Some((0, n.to_owned())); }
                    if n.starts_with("Frost_") && (n.contains("Dach") || n.contains("First")) {
                        return Some((1, n.to_owned()));
                    }
                }
                node = w.get::<ChildOf>(node)?.parent();
            }
            None
        }
        ObjectSurface::VegetationSource => None,
    }
}

struct Sample {
    mesh: Entity,
    name: String,
    point: DVec3,
    low: DVec3,
    high: DVec3,
    distance: f64,
}

// Select a point strictly within a real triangle. A bound by itself is not a contact.
fn sample(w: &World, p: &Pilot, e: Entity, gt: &GlobalTransform, mesh: &Mesh,
          kind: usize, name: String) -> Option<Sample> {
    use bevy::mesh::VertexAttributeValues::Float32x3;
    let Float32x3(v) = mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else { return None };
    let to_body = |xyz: [f32; 3]| {
        p.frame.local_to_body(gt.transform_point(Vec3::from_array(xyz)).as_dvec3())
    };
    let mut low = to_body(*v.first()?);
    let mut high = low;
    let mut low_y = low.dot(p.dir);
    let mut high_y = low_y;
    for &xyz in v {
        let q = to_body(xyz);
        let y = q.dot(p.dir);
        if y < low_y { low_y = y; low = q; }
        if y > high_y { high_y = y; high = q; }
    }
    let indices: Vec<_> = match mesh.indices() {
        Some(i) => i.iter().collect(),
        None => (0..v.len()).collect(),
    };
    let eye = w.resource::<NativeSessionPlay>().bridge.runtime().movement().foot_body();
    let mut best = f64::INFINITY;
    let mut point = None;
    for tri in indices.chunks_exact(3) {
        let a = to_body(*v.get(tri[0])?);
        let b = to_body(*v.get(tri[1])?);
        let c = to_body(*v.get(tri[2])?);
        if (b-a).cross(c-a).length_squared() < 1e-18 { continue; }
        let q = (a+b+c) / 3.;
        let score = if kind == 0 || kind == 2 {
            q.distance(low.lerp(high, 0.39))
        } else {
            // Low outer lip for roofs. Prefer a raised cap over bare litter.
            let h = q.length() - p.frame.origin_body().length();
            (h - 1.95).abs() + 0.05 * q.distance(eye) - 0.01 * (b-a).cross(c-a).length().min(1.)
        };
        if score < best { point = Some(q); best = score; }
    }
    let point = point?;
    Some(Sample { mesh: e, name, point, low, high, distance: arc(eye.normalize(), point.normalize()) })
}

fn accessible(v: &WorldView, d: DVec3) -> Option<DVec3> {
    let foot = v.support.walkable_ground(&v.terrain, d)?;
    if v.woody.iter().any(|q| arc(*q, d) < 0.56) { return None; }
    Some(foot)
}

fn straight(v: &WorldView, a: DVec3, b: DVec3, height: f64, step: f64) -> bool {
    let n = (arc(a.normalize(), b.normalize()) / 0.18).ceil().max(1.) as u32;
    let mut prev = a;
    for i in 1..=n {
        let d = a.lerp(b, f64::from(i)/f64::from(n)).normalize();
        let Some(next) = accessible(v, d) else { return false; };
        if (next.length() - prev.length()).abs() > step ||
            v.support.movement_blocked(prev, next, height, step) { return false; }
        prev = next;
    }
    true
}

struct Stand {
    foot: DVec3,
    ray: BodyHeatAim,
    min_tool: usize,
    score: f64,
}

fn options(v: &WorldView, p: &Pilot, play: &NativeSessionPlay, point: DVec3) -> Vec<Stand> {
    let mut result = Vec::new();
    let Some(e) = play.bridge.economy() else { return result };
    let rt = play.bridge.runtime();
    let set = rt.settings();
    let from = rt.movement().direction();
    let up = point.normalize();
    let near = tangent(from, up);
    let side = near.cross(up);
    for angle in [0_f64, 30., -30., 60., -60., 90., -90., 135., -135., 180.] {
        let (s,c) = angle.to_radians().sin_cos();
        for r in [0.18_f64, 0.30, 0.45, 0.6, 0.8, 1.03, 1.35, 1.7, 2.12, 2.9, 4.0] {
            let d = (point + r*(near*c + side*s)).normalize();
            let Some(foot) = accessible(v, d) else { continue; };
            let origin = foot + d * set.stand_eye_m;
            let dist = point.distance(origin);
            if dist < 0.18 { continue; }
            let forward = (point-origin)/dist;
            let pitch = forward.dot(d).asin();
            if pitch.abs() > set.max_pitch_rad - 0.015 { continue; }
            let Some(min_tool) = e.tools().iter().take(10)
                .position(|tool| tool.supported && f64::from(tool.reach_m) > dist+0.022) else { continue; };
            let ray = BodyHeatAim { frame: p.frame, origin, forward, eye_height_m: set.stand_eye_m };
            let usable = f64::from(e.selected().reach_m) > dist+0.022;
            let score = (if usable {0.} else {30.}) + min_tool as f64*2. + arc(from,d)*0.4
                + 0.5*(pitch-0.58).abs() + 0.1*angle.abs().to_radians();
            result.push(Stand { foot, ray, min_tool, score });
        }
    }
    result.sort_by(|a,b| a.score.total_cmp(&b.score));
    result
}

// Orthogonal coordinates and inputs relative to the current unmodified pose.
// Great-circle walk at constant analogue strength, then yaw and pitch at rest.
fn plan(w: &World, scene: &SceneContactQuery, rig: &Origin, kind: usize, target: &Sample) -> bool {
    let v = w.resource::<WorldView>();
    let p = w.resource::<Pilot>();
    let play = w.resource::<NativeSessionPlay>();
    let Some(e) = play.bridge.economy() else { return false; };
    let Some(surface) = play.bridge.surface() else { return false; };
    let m = play.bridge.runtime().movement();
    let set = play.bridge.runtime().settings();
    let dt = w.resource::<Time>().delta_secs_f64();
    let here = m.foot_body();
    let from = m.direction();
    let mut rays = 0;
    for s in options(v, p, play, target.point).into_iter().take(40) {
        let eye = s.ray.origin;
        let up = s.foot.normalize();
        if !straight(v, here, s.foot, set.stand_body_m, set.step_height_m) { continue; }
        let usable = f64::from(e.selected().reach_m) >= eye.distance(target.point)+0.022;
        let tool = if usable { e.selected() } else { &e.tools()[s.min_tool] };
        rays += 1;
        if rays > 6 { break; }
        let Ok(HeatTarget::Object(hit)) = resolve_heat_target(w, scene, &v.terrain, surface, tool, s.ray, SNOW_M)
            else { continue; };
        if hit.geometry.mesh != target.mesh { continue; }
        let distance = arc(from, up);
        let direction = tangent(up, from);
        let n = (distance/(dt * set.walk_speed_m_s)).ceil().max(1.);
        let strength = distance / (dt * set.walk_speed_m_s * n);
        let forward = direction.dot(m.heading()) * strength;
        let right = direction.dot(m.heading().cross(from)) * strength;
        let ahead = tangent(m.heading()-(from+up)*(m.heading().dot(up)/(1.+from.dot(up))), up);
        let yaw = s.ray.forward.dot(ahead.cross(up)).atan2(s.ray.forward.dot(ahead));
        let pitch = s.ray.forward.dot(up).asin();
        let k = (yaw.abs()/0.031).max((pitch-m.pitch()).abs()/0.032).ceil().max(1.);
        let binormal = s.ray.forward.cross(up).normalize();
        let close = target.point - s.ray.forward * 1.24 + binormal * 0.53;
        println!(concat!("TRAUFE PLAN kind={} name={} mesh={:?} first={} owned={} selected={} use_now={} ",
            "range={:.6} walk={:.6} steps={:.0} forward={:.10} right={:.10} turn={:.0} yaw_step={:.11} pitch={:.11} ",
            "foot={} eye={} hit={} low={} high={} camera={}"), LABELS[kind], target.name, target.mesh,
            e.tools()[s.min_tool].id, e.is_owned(s.min_tool), e.selected().id, usable, hit.distance_m,
            distance, n, forward, right, k, yaw/k, pitch, rig.xyz(s.foot), rig.xyz(eye),
            rig.xyz(hit.live_body_point), rig.xyz(target.low), rig.xyz(target.high), rig.xyz(close));
        return true;
    }
    false
}

fn survey(w: &World, scene: &SceneContactQuery, rig: &Origin, t: u64) {
    let p = w.resource::<Pilot>();
    let play = w.resource::<NativeSessionPlay>();
    let Some(e) = play.bridge.economy() else { return; };
    if e.sandbox() || !play.snow_ready || !play.history_ready {
        println!("TRAUFE SKIP {t} unpaid_or_unready"); return;
    }
    let rt = play.bridge.runtime();
    println!("TRAUFE START {t} tool={} reach_m={} speed={} eye={} pitch_limit={} dt={:.9} pose={} pitch_now={:.7}",
        e.selected().id, e.selected().reach_m, rt.settings().walk_speed_m_s, rt.settings().stand_eye_m,
        rt.settings().max_pitch_rad, w.resource::<Time>().delta_secs_f64(),
        rig.xyz(rt.movement().foot_body()), rt.movement().pitch());
    let meshes = w.resource::<Assets<Mesh>>();
    let mut pool: [Vec<Sample>;4] = std::array::from_fn(|_| Vec::new());
    let Some(mut q) = w.try_query::<(Entity, &GlobalTransform, &Mesh3d, &SceneContactTag)>() else { return; };
    for (entity, gt, handle, tag) in q.iter(w) {
        if !matches!(tag, SceneContactTag::SnowSurface(_) | SceneContactTag::ShaderVertexAlpha(_)) { continue; }
        let Some((kind, name)) = classify(w, entity) else { continue; };
        let Some(mesh) = meshes.get(&handle.0) else { continue; };
        if let Some(hit) = sample(w, p, entity, gt, mesh, kind, name) {
            if hit.distance <= 36.0 { pool[kind].push(hit); }
        }
    }
    for (kind, rows) in pool.iter_mut().enumerate() {
        rows.sort_by(|a,b| a.distance.total_cmp(&b.distance).then_with(|| a.name.cmp(&b.name)));
        let mut count = 0;
        for (i, row) in rows.iter().take(32).enumerate() {
            if i < 4 {
                println!("TRAUFE MESH kind={} name={} mesh={:?} point={} low={} high={}",
                    LABELS[kind], row.name, row.mesh, rig.xyz(row.point), rig.xyz(row.low), rig.xyz(row.high));
            }
            if plan(w, scene, rig, kind, row) { count += 1; }
            if count >= 8 { break; }
        }
        println!("TRAUFE COUNT kind={} available={} plans={count}", LABELS[kind], rows.len());
    }
}

fn follow(mesh: Entity) {
    if let Ok(mut live) = FOLLOW.lock() {
        if let Some(entry) = live.iter_mut().find(|(e,_)| *e == mesh) { entry.1 = 0; }
        else if live.len() < 12 { live.push((mesh, 0)); }
    }
}

// Read the *presenter's* current geometry. Never extrapolate a visual result from a receipt.
fn measure(w: &World, t: u64) {
    let Ok(mut live) = FOLLOW.lock() else { return; };
    if live.is_empty() { return; }
    let play = w.resource::<NativeSessionPlay>();
    let revision = play.bridge.confirmed_object_read().map(|r| r.revision());
    for (entity, age) in live.iter_mut() {
        *age += 1;
        let id = *entity;
        let visible = w.get::<InheritedVisibility>(id).is_some_and(|v| v.get());
        if let Some(tree) = w.get::<global_vegetation_icicles::GlobalTreeIcicle>(id) {
            println!("TRAUFE LIVE {t} mesh={id:?} revision={revision:?} visible={visible} tree_fraction={:.7}",
                tree.fraction);
        } else if let Some(owner) = w.get_resource::<NativeObjectVisuals>() {
            let Some(mesh) = w.get::<Mesh3d>(id).and_then(|h| w.resource::<Assets<Mesh>>().get(&h.0)) else { continue; };
            let mut min = 1_f32;
            let mut changed = 0;
            let mut total = 0;
            let mut depth = 0_f32;
            for k in 0..mesh.count_vertices().min(40000) {
                let Some(v) = owner.buildings.vertex_witness(id,k) else { break; };
                total += 1;
                if v.shown < 0.99999 { changed += 1; }
                min = min.min(v.shown);
                depth = depth.max((v.rest_plane.y - v.current_plane.y).abs());
            }
            println!("TRAUFE LIVE {t} mesh={id:?} revision={revision:?} visible={visible} building_vertices={total} moved={changed} min_shown={min:.7} local_y_delta={depth:.7}");
        }
    }
    live.retain(|(_, age)| *age < 26);
}

pub(super) fn scan(world: &mut World, t: u64) {
    if due() == 0 { return; }
    if BASE.get().is_none() {
        let p = world.resource::<Pilot>();
        let up = p.dir;
        let Some(base) = world.resource::<WorldView>().terrain.ground_position(up) else { return; };
        let ahead = tangent(p.heading, up);
        let _ = BASE.set(Origin { base, axes: [ahead.cross(up).normalize(), up, ahead] });
    }
    measure(world, t);
    if t != due() { return; }
    let mut system = bevy::ecs::system::SystemState::<SceneContactQuery>::new(world);
    if let Ok(scene) = system.get(world) {
        if let Some(base) = BASE.get() { survey(world, &scene, base, t); }
    }
}

pub(super) fn witness(tick: &ControlsTick, frame: u64) {
    if due() == 0 { return; }
    let Some(base) = BASE.get() else { return; };
    if let Some(sof) = &tick.solo_scene {
        for entry in &sof.object_outcomes {
            if let ObjectContactOutcome::Object(obj) = entry.outcome {
                println!("TRAUFE HIT {frame} mesh={:?} site={:?} distance={:.6} hit={} changed={}",
                    obj.geometry.mesh, obj.site.surface, obj.distance_m, base.xyz(obj.live_body_point), entry.changed);
                if entry.changed { follow(obj.geometry.mesh); }
            }
        }
    }
    if let Some(h) = tick.session.host_local_direct {
        if let global_session_bridge::SessionHeatTarget::Object(obj) = h.target {
            println!("TRAUFE HOST_SIGHT {frame} mesh={:?} distance={:.6} hit={} revision={:?}",
                obj.geometry.mesh, obj.distance_m, base.xyz(obj.live_body_point), h.object_revision);
            follow(obj.geometry.mesh);
        }
    }
}
