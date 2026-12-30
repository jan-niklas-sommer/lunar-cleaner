//! E311. Internal motif studies of the globe's separate complete showcase.
//! Never register life, inject a model, manipulate time or touch the career.
use crate::*;
use bevy::animation::AnimationPlayer;
use bevy::world_serialization::{WorldAssetRoot, WorldInstance, WorldInstanceSpawner};

const CAT: &str = "forest/claude/tiere/katze_lod0.glb";
const BED: &str = "forest/claude/tiere/koerbchen_lod0.glb";
const FIRE: &str = "forest/claude/effekte/kaminfeuer.png";
const STEAM: &str = "forest/claude/effekte/dampf.png";

type Check<T> = Result<T, &'static str>;

/// Start on the native cat's clock, frame count, expected station in metres.
fn shot(mode: &str) -> Option<(f64, u64, Option<Vec2>)> {
    Some(match mode {
        "catfire" => (8., 360, Some(Vec2::new(-0.05, 3.02))),
        "catwash" => (27., 240, Some(Vec2::new(-0.05, 3.02))),
        "catsoup" => (65., 300, Some(Vec2::new(-2.20, 5.32))),
        "catwalk" => (88., 210, None),
        "catdoor" => (141., 300, Some(Vec2::new(0.10, -3.75))),
        "catnap" => (218., 300, Some(Vec2::new(0.95, 3.02))),
        _ => return None,
    })
}

/// Existing house coordinates (+Y up, deck 2.80, entrance -Z). The portrait
/// views have their own dolly paths. No roll, digital crop or lens change.
fn framing(mode: &str, u: f32, vertical: bool, cat: Vec3) -> Check<(Vec3, Vec3)> {
    let t = u * u * u * (10. + u * (6. * u - 15.));
    let travel = |start: [f32; 3], end: [f32; 3]| Vec3::from_array(start).lerp(Vec3::from_array(end), t);
    let pair = match mode {
        "catfire" => {
            let eye = if vertical {
                travel([0.38, 3.34, 1.24], [0.20, 3.18, 1.74])
            } else {
                travel([0.98, 3.38, 1.50], [0.68, 3.14, 1.94])
            };
            (eye, travel([-0.04, 3.23, 3.40], [-0.06, 3.12, 3.23]))
        }
        "catwash" => {
            // Look across the raised paw from the hearth side. Stay clear
            // of the post at x=-1.49 and the stone lip starting at z=3.58.
            let eye = if vertical {
                travel([-1.18, 3.22, 3.44], [-1.02, 3.15, 3.54])
            } else {
                travel([-0.85, 3.24, 3.47], [-0.66, 3.12, 3.55])
            };
            (eye, travel([-0.07, 3.03, 3.07], [-0.08, 3.06, 3.09]))
        }
        "catsoup" => {
            let eye = if vertical {
                travel([-2.57, 4.24, 2.79], [-2.26, 4.14, 3.16])
            } else {
                travel([-2.97, 4.36, 2.95], [-2.68, 4.22, 3.25])
            };
            (eye, travel([-2.24, 3.46, 5.68], [-2.21, 3.42, 5.61]))
        }
        "catwalk" => {
            // The cat supplies its own continuous path and animation. Follow
            // the room-space root, keeping the small gait motion in the image.
            let shoulder = if vertical {
                travel([-0.22, 0.40, -1.32], [0.10, 0.31, -1.13])
            } else {
                travel([-0.34, 0.35, -1.17], [0.14, 0.26, -0.98])
            };
            (cat + shoulder, cat + Vec3::new(0., 0.23, -0.08))
        }
        "catdoor" => {
            // Track between the stationary globe in the hall and the door.
            let eye = if vertical {
                travel([-0.24, 3.23, -2.40], [0.05, 3.13, -2.58])
            } else {
                travel([-0.57, 3.28, -2.49], [-0.18, 3.12, -2.71])
            };
            (eye, travel([0.08, 3.18, -4.11], [0.10, 3.09, -3.91]))
        }
        "catnap" => {
            let eye = if vertical {
                travel([0.38, 3.69, 1.61], [0.74, 3.44, 1.78])
            } else {
                travel([0.37, 3.61, 2.06], [0.78, 3.40, 2.31])
            };
            (eye, travel([0.91, 3.01, 3.09], [0.95, 2.97, 3.01]))
        }
        _ => return Err("unknown_shot"),
    };
    Ok(pair)
}

fn original(world: &World, e: Entity, expected: &str) -> Check<()> {
    let root = world.get::<WorldAssetRoot>(e).ok_or("missing_original")?;
    let path = root.0.path().ok_or("missing_path")?;
    if path.path() != Path::new(expected) { return Err("unexpected_model"); }
    let instance = world.get::<WorldInstance>(e).ok_or("pending_instance")?;
    if !world.resource::<WorldInstanceSpawner>().instance_is_ready(**instance)
        || !world.resource::<AssetServer>().is_loaded_with_dependencies(root.0.id())
        || !world.get::<InheritedVisibility>(e).is_some_and(|v| v.get())
    {
        return Err("pending_original");
    }
    Ok(())
}

fn material(world: &World, e: Entity) -> Check<&StandardMaterial> {
    let mesh = world.get::<Mesh3d>(e).ok_or("mesh")?;
    let geometry = world.resource::<Assets<Mesh>>().get(&mesh.0).ok_or("pending_geometry")?;
    if geometry.count_vertices() == 0 || geometry.attribute(Mesh::ATTRIBUTE_POSITION).is_none() {
        return Err("empty_mesh");
    }
    let h = world.get::<MeshMaterial3d<StandardMaterial>>(e).ok_or("material")?;
    let m = world.resource::<Assets<StandardMaterial>>().get(&h.0).ok_or("pending_material")?;
    let images = world.resource::<Assets<Image>>();
    let mut ok = true;
    bevy::asset::VisitAssetDependencies::visit_dependencies(m, &mut |id| {
        ok &= id.try_typed::<Image>().ok().is_some_and(|i| images.get(i).is_some());
    });
    if !ok { return Err("texture"); }
    Ok(m)
}

fn inspect(world: &World, root: Entity, expected_meshes: usize, clips: usize) -> Check<()> {
    let mut stack = vec![root];
    let mut count = 0;
    let mut bound = 0;
    while let Some(e) = stack.pop() {
        if world.get::<Mesh3d>(e).is_some() {
            material(world, e)?;
            count += 1;
        }
        if let Some(player) = world.get::<AnimationPlayer>(e) {
            bound = bound.max(player.playing_animations().count());
        }
        if let Some(children) = world.get::<Children>(e) { stack.extend(children.iter()); }
    }
    if count != expected_meshes { return Err("mesh_count"); }
    if bound != clips { return Err("clip_count"); }
    Ok(())
}

fn effects(world: &World, living: Entity) -> Check<()> {
    let (mut fire, mut steam, mut light) = (0, 0, false);
    for e in world.get::<Children>(living).ok_or("room")?.iter() {
        if world.get::<PointLight>(e).is_some_and(|v| v.intensity > 0.) { light = true; }
        if world.get::<Mesh3d>(e).is_none() { continue; }
        let m = material(world, e)?;
        let Some(path) = m.base_color_texture.as_ref().and_then(|h| h.path()) else { continue };
        if !m.unlit || m.alpha_mode != AlphaMode::Blend { return Err("atlas_material"); }
        if path.path() == Path::new(FIRE) { fire += 1; }
        if path.path() == Path::new(STEAM) { steam += 1; }
    }
    if !light || fire != 3 || steam != 5 { return Err("fire_or_steam"); }
    Ok(())
}

fn frame(world: &mut World, clock: u64, first: u64, mode: &str) -> Check<()> {
    let (second, frames, station) = shot(mode).ok_or("unknown_shot")?;
    if !world.contains_resource::<CompleteHomebase>() || !world.contains_resource::<CompletePreview>()
        || world.contains_resource::<NativeSessionPlay>() || !world.resource::<GlobePlay>().economy.sandbox()
    {
        return Err("requires_separate_showcase");
    }
    let (house, pose) = world.query_filtered::<(Entity, &Transform), With<CompleteHomebaseRoot>>()
        .single(world).map(|(e, t)| (e, *t)).map_err(|_| "house")?;
    let (camera, size) = world.query_filtered::<(Entity, &Camera), With<GlobalCamera>>()
        .single(world).ok().filter(|(_, c)| c.is_active)
        .and_then(|(e, c)| c.physical_viewport_size().map(|size| (e, size)))
        .ok_or("active_camera")?;
    let mut residents = world.query_filtered::<(Entity, &Name, &ChildOf), With<WorldAssetRoot>>();
    let mut find = |name: &str| {
        let mut rows = residents.iter(world).filter(|(_, n, _)| n.as_str() == name);
        let (e, _, parent) = rows.next()?;
        rows.next().is_none().then_some((e, parent.parent()))
    };
    let (cat, room) = find("Homebase cat").ok_or("cat")?;
    let (bed, parent) = find("Cat basket").ok_or("basket")?;
    if room != parent || world.get::<Name>(room).is_none_or(|n| n.as_str() != "Homebase life") {
        return Err("room_mismatch");
    }
    let at = world.get::<Transform>(cat).ok_or("cat_transform")?.translation;
    let index = clock.saturating_sub(first);
    let u = (index as f32 / (frames - 1) as f32).clamp(0., 1.);
    let (eye, target) = framing(mode, u, size.y > size.x, at)?;
    let view = Transform::from_translation(pose.transform_point(eye))
        .looking_at(pose.transform_point(target), pose.rotation * Vec3::Y);
    // The only write. Move in before checking visibility so the existing
    // distance-based wake-up can run normally during the pre-roll.
    *world.get_mut::<Transform>(camera).ok_or("camera_pose")? = view;
    if clock < first || index >= frames { return Ok(()); }

    let play = world.resource::<GlobePlay>();
    if play.fatal_visual || play.shop || play.total_receipts != 0 { return Err("showcase_changed"); }
    original(world, house, preview_world_support::HOMEBASE_MODEL_PATH)?;
    original(world, cat, CAT)?;
    original(world, bed, BED)?;
    inspect(world, house, 306, 1)?;
    inspect(world, cat, 12, 5)?;
    inspect(world, bed, 3, 0)?;
    effects(world, room)?;
    let offset = std::env::var("FOREST_CAT_SECONDS").ok()
        .and_then(|s| s.parse::<f32>().ok()).unwrap_or_default();
    let now = world.resource::<Time>().elapsed_secs_f64() + f64::from(offset);
    let expected = second + index as f64 / 30.;
    if !now.is_finite() || (now - expected).abs() > 0.15 { return Err("clock_offset"); }
    let local = Vec2::new(at.x, at.z);
    let inside = station.map_or_else(
        || (-2.4..-2.0).contains(&at.x) && (1.0..3.5).contains(&at.z),
        |q| local.distance(q) < 0.03,
    );
    if !inside { return Err("cat_off_mark"); }
    if index % 30 == 0 || index + 1 == frames {
        println!("CAT STUDY mode={mode} clock={clock} image={index} room_s={now:.3} viewport={}x{} cat={:.3},{:.3},{:.3} source=complete_internal",
            size.x, size.y, at.x, at.y, at.z);
    }
    Ok(())
}

pub(super) fn camera(world: &mut World, clock: u64, mode: &str) {
    if !mode.starts_with("cat") { return; }
    let Some(first) = std::env::var("FILM_FIRST").ok().and_then(|v| v.parse::<u64>().ok()) else {
        if clock % 30 == 0 { println!("CAT BLOCK clock={clock} code=missing_first"); }
        return;
    };
    if let Err(code) = frame(world, clock, first, mode) {
        if clock >= first {
            println!("CAT BLOCK clock={clock} code={code}");
        } else if clock % 30 == 0 {
            println!("CAT WAIT clock={clock} code={code}");
        }
    }
}
