//! Optional close-up QA only. Choose a shot from loaded E245 geometry,
//! walk there using the regular forward key and turn by relative mouse
//! motion. No tool use, coordinate writes or synthetic frost reads.
use super::{Check, Proof, Step};
use crate::{
    AccumulatedMouseMotion, NativeSessionPlay, Pilot, WorldView,
    global_object_frost::{ObjectSurface, active_geometry},
    native_scanner::{Scanner, Source},
    preview_scene_contact::SceneContactTag,
};
use bevy::{math::DVec3, mesh::VertexAttributeValues, prelude::*};

pub(super) struct Walk {
    pub kind: ObjectSurface,
    target: Option<DVec3>,
    start: Option<DVec3>,
    frames: u32,
    photo: bool,
    last: f64,
    stuck: u32,
}

impl Walk {
    pub fn from_env() -> Result<Option<Self>, String> {
        let Ok(value) = std::env::var("RESTSCANNER_CONTACT") else {
            return Ok(None);
        };
        let kind = match value.as_str() {
            "building" => ObjectSurface::BuildingShell,
            "plant" => ObjectSurface::VegetationSnow,
            _ => return Err("unknown contact proof".into()),
        };
        Ok(Some(Self {
            kind,
            target: None,
            start: None,
            frames: 0,
            photo: false,
            last: f64::MAX,
            stuck: 0,
        }))
    }
}

fn choose(world: &mut World, kind: ObjectSurface) -> Check<DVec3> {
    let mut q = world.query::<(Entity, &SceneContactTag, &GlobalTransform, &Mesh3d)>();
    let pilot = world.resource::<Pilot>();
    let view = world.resource::<WorldView>();
    let bridge = &world.resource::<NativeSessionPlay>().bridge;
    let eye = bridge.camera().origin_body;
    let reach = f64::from(bridge.economy().ok_or("no tool")?.selected().reach_m);
    let height = eye.distance(bridge.runtime().movement().foot_body());
    let meshes = world.resource::<Assets<Mesh>>();
    let mut best: Option<(f64, DVec3)> = None;
    let mut tagged = 0;
    let mut close = 0;
    let mut possible = 0;
    // A one-shot fixture selection. Geometry only positions this external
    // observer. The actual verified hit must later come from the live pulse.
    for (entity, tag, tr, handle) in q.iter(world).take(8192) {
        if !matches!(
            tag,
            SceneContactTag::SnowSurface(_) | SceneContactTag::ShaderVertexAlpha(_)
        ) || !active_geometry(world, entity).is_ok_and(|g| g.surface == kind)
        {
            continue;
        }
        tagged += 1;
        let Some(mesh) = meshes.get(handle.0.id()) else {
            continue;
        };
        let Ok(VertexAttributeValues::Float32x3(p)) = mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        for v in p.iter().step_by(p.len().div_ceil(96).max(1)) {
            let pos = pilot
                .frame
                .local_to_body(tr.transform_point(Vec3::from_array(*v)).as_dvec3());
            let d = eye.distance(pos);
            if !(reach..25.).contains(&d) || best.is_some_and(|(score, _)| d >= score) {
                continue;
            }
            close += 1;
            let to_camera = (eye - pos)
                .reject_from_normalized(pos.normalize())
                .normalize_or_zero();
            if to_camera == DVec3::ZERO {
                continue;
            }
            let approach = (pos + to_camera * reach * 0.78).normalize();
            let Some(foot) = view.support.walkable_ground(&view.terrain, approach) else {
                continue;
            };
            let gap = (foot + height * approach).distance(pos);
            if gap > reach * 0.94 {
                continue;
            }
            possible += 1;
            let score = d + 3. * gap;
            if best.is_none_or(|(other, _)| score < other) {
                best = Some((score, pos));
            }
        }
    }
    eprintln!(
        "RESTSCANNER_QA target={kind:?} meshes={tagged} nearby={close} approaches={possible}"
    );
    best.map(|(_, v)| v)
        .ok_or("no reachable eye-height shot in the loaded fixture")
}

pub(super) fn step(proof: &mut Proof, world: &mut World) -> Check<()> {
    let walk = proof.walk.as_mut().ok_or("no contact probe")?;
    let target = match walk.target {
        Some(p) => p,
        None => {
            let p = choose(world, walk.kind)?;
            walk.target = Some(p);
            p
        }
    };
    let bridge = &world.resource::<NativeSessionPlay>().bridge;
    let tool = bridge.economy().ok_or("no active wallet")?.selected();
    if tool.id != "atem" || bridge.area_m2() != Some(0.) || bridge.source_sequence() != Some(0) {
        return Err("unexpected contact proof action");
    }
    let reach = f64::from(tool.reach_m);
    let body = bridge.runtime().movement();
    let eye = bridge.camera();
    let v = target - eye.origin_body;
    let dist = v.length();
    walk.start.get_or_insert(body.foot_body());
    let yaw = v.dot(eye.right).atan2(v.dot(body.heading()));
    let pitch = v.normalize().dot(eye.up).clamp(-1., 1.).asin() - body.pitch();
    walk.frames += 1;
    walk.stuck = if (walk.last - dist).abs() < 0.00005 {
        walk.stuck + 1
    } else {
        0
    };
    walk.last = dist;
    if walk.frames % 32 == 1 {
        eprintln!(
            "RESTSCANNER_QA approach frame={} d={dist:.4} yaw={yaw:.3} pitch={pitch:.3}",
            walk.frames
        );
    }
    if walk.frames > 1200 || walk.stuck > 90 {
        return Err("walk was blocked before contact");
    }
    if yaw.abs() > 0.012 || pitch.abs() > 0.012 {
        let delta = Vec2::new(
            yaw.clamp(-0.2, 0.2) as f32,
            -pitch.clamp(-0.18, 0.18) as f32,
        );
        world.resource_mut::<AccumulatedMouseMotion>().delta = delta / 0.0025;
        return Ok(());
    }
    if !walk.photo && dist < 2.8 {
        walk.photo = true;
        proof.take(world, "09-ansatz.png", Step::Approach);
    } else if dist > reach * 0.94 {
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        proof.key = Some(KeyCode::KeyW);
    } else {
        let travelled = body
            .foot_body()
            .distance(walk.start.expect("recorded start"));
        proof.report.push_str(&format!(
            "approach={:?} walk_displacement_m={travelled:.4} tool=atem reach_m={reach:.4}\n",
            walk.kind
        ));
        proof.press(world, KeyCode::KeyV, Step::ObjectPulse);
    }
    Ok(())
}

pub(super) fn contact(proof: &Proof, world: &World) -> Option<(f64, f32)> {
    let scanner = world.resource::<Scanner>();
    let Source::Coating(o) = scanner.focus()?.source else {
        return None;
    };
    let read = world
        .resource::<NativeSessionPlay>()
        .bridge
        .confirmed_object_read()?;
    let value = read.coverage_at(&o.site)?;
    (o.site.surface == proof.walk.as_ref()?.kind && value == o.coverage && value > 0.)
        .then_some((o.distance_m, value))
}
