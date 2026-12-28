//! One unlit quad per layer, no persistent ribbons or trail entities.
//! A frame is rebuilt from the two presenters' current, clipped endpoints.
use super::{
    AssetDirectory, Frame, IDS, Quality,
    library::{self, CELLS, Paint},
    mount::Outlets,
};
use bevy::{light::NotShadowCaster, mesh::MeshTag, prelude::*};

const CAP: usize = 12;
const SPLASH: usize = IDS.len();

#[derive(Component)]
pub(crate) struct Slot(usize);

pub(super) fn setup(
    mut commands: Commands,
    root: Res<AssetDirectory>,
    quality: Res<Quality>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<Paint>>,
    mut images: ResMut<Assets<Image>>,
) {
    if *quality == Quality::Off {
        return;
    }
    let png = root.0.join("tool_vfx/frames.png");
    let result = std::fs::read(&png)
        .map_err(|e| e.to_string())
        .and_then(|bytes| library::unpack(&bytes));
    let image = match result {
        Ok(image) => image,
        Err(e) => {
            error!(
                "E263 {}: {e}. Rebuild forest_preview_assets.",
                png.display()
            );
            return;
        }
    };
    info!(
        "TOOL_VFX_READY quality={quality:?} slots={CAP} layers={} texture_bytes={}",
        image.texture_descriptor.size.depth_or_array_layers,
        image.data.as_ref().unwrap().len()
    );
    let handle = materials.add(Paint {
        cells: images.add(image),
    });
    let mesh = meshes.add(Rectangle::new(1., 1.));
    for i in 0..CAP {
        commands.spawn((
            Slot(i),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(handle.clone()),
            MeshTag::new(0),
            Visibility::Hidden,
            NotShadowCaster,
        ));
    }
}

/// Submit once per visible pose, in the same render-origin space as the camera.
/// For direct tools the endpoints are the two limits of the visible stroke.
/// For a projectile, end is its actual body centre, start bounds the short tail.
/// No extrapolation, impact inference, or retention across frames.
#[derive(Clone, Copy)]
pub struct Stroke {
    pub id: &'static str,
    pub start: Vec3,
    pub end: Vec3,
    pub width: f32,
    pub phase: f32,
    pub opacity: f32,
}

#[derive(Resource, Default)]
pub struct Extra {
    samples: [Option<Stroke>; CAP],
}
impl Extra {
    pub fn submit(&mut self, stroke: Stroke) -> bool {
        if let Some(slot) = self.samples.iter_mut().find(|s| s.is_none()) {
            *slot = Some(stroke);
            true
        } else {
            false
        }
    }
}

#[derive(Clone, Copy)]
struct Ink {
    transform: Transform,
    tag: u32,
}

// The high byte is a discrete shader mode. A quantised depth ratio
// cannot represent the nearest crouched outlet of a long stroke.
#[repr(u32)]
enum ProjectionMode {
    HeadOn = 0,
    Ribbon = 1,
    Billboard = 2,
}

fn tag(row: usize, phase: f32, alpha: f32, mode: ProjectionMode) -> u32 {
    let v = phase.rem_euclid(1.) * CELLS as f32;
    let byte = |x: f32| (255. * x.clamp(0., 1.)).round() as u32;
    (row * CELLS + v.floor() as usize % CELLS) as u32
        | byte(v.fract()) << 8
        | byte(alpha) << 16
        | (mode as u32) << 24
}

//+X follows the outlet-to-contact segment. +Z must face the viewer so the
// default back-face culling keeps winding and depth testing intact.
fn ribbon(eye: Transform, s: Stroke) -> Option<Ink> {
    let row = IDS.iter().position(|&id| id == s.id)?;
    if !s.opacity.is_finite()
        || s.opacity <= 0.
        || !s.width.is_finite()
        || s.width <= 0.
        || !s.phase.is_finite()
        || !s.start.is_finite()
        || !s.end.is_finite()
    {
        return None;
    }
    let a = s.start - eye.translation;
    let b = s.end - eye.translation;
    let da = a.dot(*eye.forward());
    let db = b.dot(*eye.forward());
    if da.max(db) <= 0. {
        return None;
    }
    let delta = b - a;
    if !delta.is_finite() || delta.length_squared() <= f32::EPSILON {
        return None;
    }
    // A direct look along the stroke has no stable cross product. Show
    // the front of the same painted body instead of losing the entire
    // effect or swinging a full-length band sideways across the camera.
    if db > 0. && da > 0. && a.normalize().cross(b.normalize()).length_squared() < 0.0016 {
        let center = if row >= 10 || db <= da {
            s.end
        } else {
            s.start
        };
        let size = s.width.min(delta.length()) * 0.62;
        return Some(Ink {
            transform: Transform::from_translation(center)
                .with_rotation(eye.rotation)
                .with_scale(Vec3::new(size, size, 1.)),
            tag: tag(row, s.phase, s.opacity, ProjectionMode::HeadOn),
        });
    }
    if row >= 10 {
        if db <= 0. {
            return None;
        }
        // Preserve the round body when viewing along the travel direction.
        // Roll the artwork around its painted centre, not around the tail.
        let z = -b.try_normalize()?;
        let x = delta
            .reject_from_normalized(z)
            .try_normalize()
            .unwrap_or_else(|| {
                eye.right()
                    .as_vec3()
                    .reject_from_normalized(z)
                    .normalize_or(Vec3::Y)
            });
        let y = z.cross(x);
        let pivot = [207., 229., 225., 213.][row - 10] / 256.;
        let length = (2. * s.width).min(delta.length() / pivot);
        let transform = Transform {
            translation: s.end + x * ((0.5 - pivot) * length),
            rotation: Quat::from_mat3(&Mat3::from_cols(x, y, z)),
            scale: Vec3::new(length, length * 0.5, 1.),
        };
        return Some(Ink {
            transform,
            tag: tag(row, s.phase, s.opacity, ProjectionMode::Billboard),
        });
    }
    let x = delta.try_normalize()?;
    let y = x.cross(a).try_normalize()?;
    let z = x.cross(y);
    let height = s.width.min((b - a).length() * 1.8);
    let transform = Transform {
        translation: (s.start + s.end) * 0.5,
        rotation: Quat::from_mat3(&Mat3::from_cols(x, y, z)),
        scale: Vec3::new((b - a).length(), height, 1.),
    };
    Some(Ink {
        transform,
        tag: tag(row, s.phase, s.opacity, ProjectionMode::Ribbon),
    })
}

#[derive(Default)]
struct Batch {
    inks: [Option<Ink>; CAP],
    n: usize,
}

impl Batch {
    fn push(&mut self, stroke: Option<Ink>) {
        if let Some(item) = stroke
            && self.n < CAP
        {
            self.inks[self.n] = Some(item);
            self.n += 1;
        }
    }

    fn emit(&mut self, f: &Frame, tips: &Outlets, q: Quality) {
        if q == Quality::Off || !f.equipped {
            return;
        }
        let speed = if f.reduced { 0.48 } else { 1. };
        if let Some((point, age)) = f.splash
            && q != Quality::Low
        {
            let size = f.width.unwrap_or_default();
            if size > 0. {
                self.push(Some(Ink {
                    transform: Transform::from_translation(point)
                        .with_rotation(f.eye.rotation)
                        .with_scale(Vec3::new(size, size * 0.5, 1.)),
                    tag: tag(
                        SPLASH,
                        age * speed * 2.7,
                        (1. - age / 0.32) * 0.87,
                        ProjectionMode::Billboard,
                    ),
                }));
            }
        }
        let Some(end) = f.end else {
            return;
        };
        let row = IDS.iter().position(|&id| id == f.id).unwrap();
        if row >= 10 {
            return;
        } // a projectile must have its own pose
        let strength = f.opacity * if f.reduced { 0.78 } else { 1. };
        let turn = f.age * speed * if row == 0 { 1.25 } else { 1.8 };
        for (i, &start) in tips.0.iter().enumerate() {
            let Some(mut from) = start else {
                continue;
            };
            if row == 0 {
                // Clip the mouth-to-contact stroke to just below the lower
                // edge of the ego view. Otherwise most of the texture is
                // behind the near plane and only its faint last puff shows.
                let a = from - f.eye.translation;
                let b = end - f.eye.translation;
                let margin = |p: Vec3| p.dot(*f.eye.up()) + 0.46 * p.dot(*f.eye.forward());
                let (lo, hi) = (margin(a), margin(b));
                if lo < 0. && hi > 0. {
                    from = from.lerp(end, -lo / (hi - lo));
                }
            }
            let to = from.lerp(end, 0.68 + 0.32 * f.opacity);
            let d = (to - f.eye.translation).dot(*f.eye.forward());
            let mut width = f.width.unwrap_or(d * 0.44).min(d * 0.19);
            if row == 0 {
                width = d * 0.34;
            }
            if row == 1 {
                width = d * 0.23;
            }
            if row == 9 {
                width = d * 0.17;
            }
            if row == 6 {
                width *= 0.76;
            }
            let stroke = Stroke {
                id: f.id,
                start: from,
                end: to,
                width,
                phase: turn + i as f32 * 0.39,
                opacity: strength * if row == 6 { 0.85 } else { 0.96 },
            };
            self.push(ribbon(f.eye, stroke));
            if q == Quality::High && row == 9 && !f.reduced {
                // Smaller clots trail the main droplet near the nozzle.
                self.push(ribbon(
                    f.eye,
                    Stroke {
                        end: from.lerp(to, 0.5 + 0.09 * (turn * std::f32::consts::TAU).sin()),
                        phase: turn + 0.45,
                        width: width * 0.42,
                        opacity: strength * 0.76,
                        ..stroke
                    },
                ));
            }
            if q != Quality::Low && (4..=8).contains(&row) && !f.reduced {
                // A smaller, phase-offset tongue curls along the near side.
                // Keep both ends inside the existing contact segment.
                self.push(ribbon(
                    f.eye,
                    Stroke {
                        end: from.lerp(to, 0.78),
                        phase: stroke.phase + 0.42,
                        width: width * 0.71,
                        opacity: strength * 0.35,
                        ..stroke
                    },
                ));
            }
        }
    }
}

pub(super) fn draw(
    f: Res<Frame>,
    tips: Res<Outlets>,
    quality: Res<Quality>,
    mut extra: ResMut<Extra>,
    mut slots: Query<(&Slot, &mut Visibility, &mut Transform, &mut MeshTag)>,
) {
    let mut batch = Batch::default();
    batch.emit(&f, &tips, *quality);
    for mut sample in extra.samples.iter_mut().filter_map(Option::take) {
        // A dropped camera invalidates even externally submitted samples.
        if f.id.is_empty() {
            continue;
        }
        if f.reduced {
            sample.phase *= 0.48;
            sample.opacity *= 0.78;
        }
        // Cull tiny distant effects before submission as well as Bevy's
        // normal per-camera frustum test on each transformed quad.
        if sample.start.distance_squared(f.eye.translation) < (sample.width * 512.).powi(2) {
            batch.push(ribbon(f.eye, sample));
        }
    }
    for (slot, mut visibility, mut transform, mut mesh_tag) in &mut slots {
        if let Some(ink) = batch.inks[slot.0] {
            visibility.set_if_neq(Visibility::Inherited);
            transform.set_if_neq(ink.transform);
            mesh_tag.value = ink.tag;
        } else {
            visibility.set_if_neq(Visibility::Hidden);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn head_on_views_keep_the_front_without_a_sideways_trail() {
        for id in IDS {
            let pose = Stroke {
                id,
                start: -Vec3::Z,
                end: Vec3::NEG_Z * 3.,
                width: 0.6,
                phase: 0.25,
                opacity: 1.,
            };
            let ink = ribbon(Transform::IDENTITY, pose).unwrap();
            assert_eq!(ink.tag >> 24, 0);
            assert!(ink.transform.scale.x <= pose.width);
            assert!(ink.transform.translation.x.abs() < 1e-6);
            assert_eq!(
                ink.transform.translation,
                if IDS[10..].contains(&id) {
                    pose.end
                } else {
                    pose.start
                }
            );
        }
    }

    #[test]
    fn crouched_long_range_strokes_use_the_projected_ribbon() {
        let start = Vec3::new(0.064, -0.05, -0.19);
        let end = Vec3::NEG_Z * 30.;
        let pose = Stroke {
            id: "lava_gun",
            start,
            end,
            width: 0.5,
            phase: 0.2,
            opacity: 1.,
        };
        let ink = ribbon(Transform::IDENTITY, pose).unwrap();
        assert_eq!(ink.tag >> 24, ProjectionMode::Ribbon as u32);
        for (u, expected) in [(0., start), (1., end)] {
            let axis = ink.transform.transform_point(Vec3::new(u - 0.5, 0., 0.));
            assert!(axis.distance(expected) < 1e-5);
            // Mirror the vertex projection at both ends of a 30 m view.
            let w = -axis.z;
            let tip = ink
                .transform
                .transform_point(Vec3::new(u - 0.5, 0.5 * w / -end.z, 0.));
            let size = (tip.truncate() / -tip.z - axis.truncate() / w).length();
            assert!((size - pose.width * 0.5 / -end.z).abs() < 1e-5);
        }
    }

    #[test]
    fn both_players_fit_even_with_twin_outlets() {
        let frame = Frame {
            id: IDS[6],
            equipped: true,
            end: Some(-Vec3::Z * 2.),
            width: Some(1.6),
            opacity: 1.,
            ..default()
        };
        let tips = Outlets([
            Some(Vec3::new(-0.15, -0.1, -0.5)),
            Some(Vec3::new(0.15, -0.1, -0.5)),
        ]);
        for (profile, expected) in [(Quality::Low, 4), (Quality::Medium, 8), (Quality::High, 8)] {
            let mut batch = Batch::default();
            for _ in 0..2 {
                batch.emit(&frame, &tips, profile);
            }
            assert_eq!(batch.n, expected);
        }
    }

    #[test]
    fn budget_and_layers() {
        let s = Stroke {
            id: "plasmawerfer",
            start: Vec3::new(1., 0., -2.),
            end: -Vec3::Z,
            width: 0.2,
            phase: 0.999,
            opacity: 1.,
        };
        let mut extra = Extra::default();
        for _ in 0..CAP {
            assert!(extra.submit(s));
        }
        assert!(!extra.submit(s));
        let ink = ribbon(Transform::IDENTITY, s).unwrap();
        assert_eq!(ink.tag & 255, 13 * 12 + 11);
        assert!(ink.transform.forward().dot(ink.transform.translation) > 0.);
        assert!(ribbon(Transform::IDENTITY, Stroke { start: s.end, ..s }).is_none());
        assert!(
            ribbon(
                Transform::IDENTITY,
                Stroke {
                    end: Vec3::NAN,
                    ..s
                }
            )
            .is_none()
        );
        for row in 0..=SPLASH {
            for phase in [-0.01, 0., 0.4, 1., 1.00001, 881.56] {
                assert_eq!(
                    (tag(row, phase, 1., ProjectionMode::Billboard) & 255) / 12,
                    row as u32
                );
            }
        }
    }
}
