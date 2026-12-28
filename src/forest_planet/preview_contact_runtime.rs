//! Native woodland preview bridge: one actual visible contact for local thaw.
//! Owns no frost, economy, camera or input state. The caller supplies the
//! selected tool's configured reach and the current Patch surface sampler,
//! then routes a Ground or Local target to its existing authority exactly once.

use crate::preview_aim::{AimRay, ContactKind, SceneKind, first_contact};
use crate::preview_scene_contact::{SceneContactError, SceneContactQuery};
use bevy::math::{Vec2, Vec3};

/// Visible local-world earth/snow height at chart x/z. Use actual terrain
/// surface height (not walking support height, which can include cabin floors
/// and stairs). None means outside the supported chart. The caller supplies
/// the authoritative snow presence; this bridge does not create frost state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundSurface {
    pub height_m: f32,
    pub snow_present: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ThawSurface {
    /// This contact can be submitted to the existing planetary ground mask.
    Ground,
    /// Stable direct mesh surface ID. A local roof/wall/icicle contact must
    /// retain this ID and actual 3D point; do not convert it to an unrestricted
    /// planet XZ disc or generate a second ground receipt.
    Local(u64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThawTarget {
    pub point: Vec3,
    pub world_xz: Vec2,
    pub distance_m: f32,
    pub surface: ThawSurface,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ContactOutcome {
    Target(ThawTarget),
    Miss,
    InvalidRay,
    InvalidTerrain,
    OutsidePatch,
    BareTerrain,
    Blocked,
    SceneUnavailable(SceneContactError),
}

impl ContactOutcome {
    /// The only actionable outcome. No marker, heat tick or economic receipt
    /// may be derived from an error, a blocked contact or an out-of-range miss.
    pub fn target(self) -> Option<ThawTarget> {
        match self {
            Self::Target(target) => Some(target),
            _ => None,
        }
    }
}

/// Pick the actual first visible terrain or tagged mesh contact, inside the
/// currently equipped profile's reach. The Bevy adapter already enforces
/// explicit ShaderVertexAlpha tags, so fully discarded snow does not block or
/// become a target. If scene geometry is unavailable, fail closed; never
/// fall back to terrain behind a potentially unknown wall.
pub fn resolve_contact(
    scene: &SceneContactQuery<'_, '_>,
    origin: Vec3,
    forward: Vec3,
    reach_m: f32,
    terrain: impl FnMut(Vec2) -> Option<GroundSurface>,
) -> ContactOutcome {
    resolve_contact_with_surface(scene, origin, forward, reach_m, terrain).0
}

/// Same authority decision as resolve_contact, with optional world point
/// and facing normal for rendering. Blockers can have a surface but never
/// a target. Terrain currently supplies a provisional upright normal.
pub fn resolve_contact_with_surface(
    scene: &SceneContactQuery<'_, '_>,
    origin: Vec3,
    forward: Vec3,
    reach_m: f32,
    mut terrain: impl FnMut(Vec2) -> Option<GroundSurface>,
) -> (ContactOutcome, Option<(Vec3, Vec3)>) {
    let Some(ray) = AimRay::new(origin, forward, reach_m) else {
        return (ContactOutcome::InvalidRay, None);
    };
    let hits = match scene.collect_with_surfaces(ray) {
        Ok(hits) => hits,
        Err(error) => return (ContactOutcome::SceneUnavailable(error), None),
    };
    let mut invalid_terrain = false;
    let contact = first_contact(
        ray,
        |xz| {
            let sample = terrain(xz)?;
            if !sample.height_m.is_finite() {
                invalid_terrain = true;
                return None;
            }
            Some(sample.height_m)
        },
        hits.iter().map(|h| h.hit),
    );
    if invalid_terrain {
        return (ContactOutcome::InvalidTerrain, None);
    }
    let Some(contact) = contact else {
        return (ContactOutcome::Miss, None);
    };
    let world_xz = Vec2::new(contact.point.x, contact.point.z);
    // Match the exact winning candidate, not merely the nearest distance.
    // A coincident blocker or a smaller snow ID can win the authority tie.
    let geometry = |kind| {
        hits.iter()
            .find(|h| h.hit.distance_m == contact.distance_m && h.hit.kind == kind)
            .and_then(|h| h.surface)
    };
    let (surface, visual) = match contact.kind {
        ContactKind::SolidBlocker => {
            return (ContactOutcome::Blocked, geometry(SceneKind::SolidBlocker));
        }
        ContactKind::OutsidePatch => return (ContactOutcome::OutsidePatch, None),
        ContactKind::LocalSnow(id) => {
            (ThawSurface::Local(id), geometry(SceneKind::SnowSurface(id)))
        }
        ContactKind::GroundSnow => {
            // Bare earth still blocks everything behind it. The ray marcher
            // uses the real visible surface height regardless of frost state,
            // then we ask the caller's authority whether snow remains there.
            let Some(sample) = terrain(world_xz) else {
                return (ContactOutcome::OutsidePatch, None);
            };
            if !sample.height_m.is_finite() {
                return (ContactOutcome::InvalidTerrain, None);
            }
            let visual = Some((contact.point, Vec3::Y));
            if !sample.snow_present {
                return (ContactOutcome::BareTerrain, visual);
            }
            (ThawSurface::Ground, visual)
        }
    };
    // Preserve the actual 3D contact and its x/z projection. The selected
    // profile is the ONLY distance limit; no standing-height or debug fallback.
    if !contact.point.is_finite()
        || !contact.distance_m.is_finite()
        || contact.distance_m < 0.
        || contact.distance_m > ray.reach_m()
    {
        return (ContactOutcome::InvalidRay, None);
    }
    (
        ContactOutcome::Target(ThawTarget {
            point: contact.point,
            world_xz,
            distance_m: contact.distance_m,
            surface,
        }),
        visual,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview_scene_contact::SceneContactTag;
    use bevy::{
        asset::RenderAssetUsages,
        ecs::system::SystemState,
        mesh::{Indices, PrimitiveTopology},
        prelude::*,
    };

    fn ground(y: f32, snow: bool) -> impl FnMut(Vec2) -> Option<GroundSurface> {
        move |_| {
            Some(GroundSurface {
                height_m: y,
                snow_present: snow,
            })
        }
    }

    fn resolve(
        world: &mut World,
        origin: Vec3,
        forward: Vec3,
        reach: f32,
        ground: impl FnMut(Vec2) -> Option<GroundSurface>,
    ) -> ContactOutcome {
        let mut state = SystemState::<SceneContactQuery>::new(world);
        let scene = state.get(world).unwrap();
        resolve_contact(&scene, origin, forward, reach, ground)
    }

    fn make_world() -> World {
        let mut world = World::new();
        world.insert_resource(Assets::<Mesh>::default());
        world
    }

    fn mesh(positions: Vec<[f32; 3]>, alpha: Option<Vec<f32>>) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::MAIN_WORLD,
        );
        let len = positions.len() as u32;
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_indices(Indices::U32((0..len).collect()));
        if let Some(alpha) = alpha {
            mesh.insert_attribute(
                Mesh::ATTRIBUTE_COLOR,
                alpha
                    .into_iter()
                    .map(|a| [1., 1., 1., a])
                    .collect::<Vec<_>>(),
            );
        }
        mesh
    }

    fn wall(z: f32) -> [[f32; 3]; 3] {
        [[0., 0., z], [1., 0., z], [0., 1., z]]
    }
    fn roof(y: f32) -> [[f32; 3]; 3] {
        [[0., y, 0.], [1., y, 0.], [0., y, 1.]]
    }

    fn spawn(world: &mut World, mesh: Mesh, tag: Option<SceneContactTag>, visible: bool) -> Entity {
        let handle = world.resource_mut::<Assets<Mesh>>().add(mesh);
        let mut e = world.spawn((
            Mesh3d(handle),
            GlobalTransform::IDENTITY,
            if visible {
                InheritedVisibility::VISIBLE
            } else {
                InheritedVisibility::HIDDEN
            },
        ));
        if let Some(tag) = tag {
            e.insert(tag);
        }
        e.id()
    }

    #[test]
    fn tree_owner_follows_visible_geometry_not_the_batch_or_blocked_branch() {
        use crate::preview_scene_contact::TreeSurface;
        let mut w = make_world();
        let id = 0xe281_0000_0000_0001;
        let branch = spawn(
            &mut w,
            mesh(wall(0.7).to_vec(), None),
            Some(SceneContactTag::SolidBlocker),
            true,
        );
        w.entity_mut(branch).insert(TreeSurface::Branch(id));
        let p = Vec3::new(0.2, 0.1, 0.);
        let pick = |w: &mut World| resolve(w, p, Vec3::Z, 1., ground(-1., true));
        assert_eq!(
            pick(&mut w).target().unwrap().surface,
            ThawSurface::Local(id)
        );
        let mut tri = wall(0.3).to_vec();
        tri.extend(wall(0.5));
        let cap = spawn(
            &mut w,
            mesh(tri, Some(vec![0., 0., 0., 1., 1., 1.])),
            Some(SceneContactTag::SnowSurface(57)),
            true,
        );
        w.entity_mut(cap)
            .insert(TreeSurface::Caps(vec![(1, Some(id + 1)), (2, Some(id))]));
        let target = pick(&mut w).target().unwrap();
        assert_eq!(target.surface, ThawSurface::Local(id));
        assert!((target.distance_m - 0.5).abs() < 0.00001);
        spawn(
            &mut w,
            mesh(wall(0.1).to_vec(), None),
            Some(SceneContactTag::SolidBlocker),
            true,
        );
        assert_eq!(pick(&mut w), ContactOutcome::Blocked);
        assert_eq!(
            resolve(
                &mut w,
                Vec3::new(0.8, 0.8, 0.),
                Vec3::Z,
                1.,
                ground(-1., true)
            ),
            ContactOutcome::Miss
        );
    }

    #[test]
    fn sloping_wall_returns_facing_geometry_without_authorizing_thaw() {
        for reverse in [false, true] {
            let mut world = make_world();
            let mut face = [[0., 0., 0.3], [1., 0., 0.8], [0., 1., 0.3]];
            if reverse {
                face.swap(1, 2);
            }
            spawn(
                &mut world,
                mesh(face.to_vec(), None),
                Some(SceneContactTag::SolidBlocker),
                true,
            );
            // Even a slightly closer snow layer loses to this coincident blocker.
            spawn(
                &mut world,
                mesh(wall(0.39995).to_vec(), None),
                Some(SceneContactTag::SnowSurface(42)),
                true,
            );
            let mut state = SystemState::<SceneContactQuery>::new(&mut world);
            let scene = state.get(&world).unwrap();
            let origin = Vec3::new(0.2, 0.1, 0.);
            let (outcome, visual) =
                resolve_contact_with_surface(&scene, origin, Vec3::Z, 1., ground(-1., true));
            assert_eq!(outcome, ContactOutcome::Blocked);
            assert!(outcome.target().is_none());
            assert_eq!(
                outcome,
                resolve_contact(&scene, origin, Vec3::Z, 1., ground(-1., true))
            );
            let (point, normal) = visual.unwrap();
            assert!(point.distance(Vec3::new(0.2, 0.1, 0.4)) < 1e-5);
            assert!(normal.distance(Vec3::new(0.5, 0., -1.).normalize()) < 1e-5);
        }
    }

    #[test]
    fn shader_discard_uses_the_second_triangles_geometry() {
        let mut world = make_world();
        let mut triangles = wall(0.15).to_vec();
        triangles.extend([[0., 0., 0.3], [1., 0., 0.3], [0., 1., 0.8]]);
        spawn(
            &mut world,
            mesh(triangles, Some(vec![0., 0., 0., 1., 1., 1.])),
            Some(SceneContactTag::ShaderVertexAlpha(5)),
            true,
        );
        let mut state = SystemState::<SceneContactQuery>::new(&mut world);
        let scene = state.get(&world).unwrap();
        let origin = Vec3::new(0.1, 0.2, 0.);
        let (outcome, visual) =
            resolve_contact_with_surface(&scene, origin, Vec3::Z, 1., ground(-1., true));
        let target = outcome.target().unwrap();
        let (point, normal) = visual.unwrap();
        assert_eq!(target.surface, ThawSurface::Local(5));
        assert!(point.distance(target.point) < 1e-5);
        assert!(point.distance(Vec3::new(0.1, 0.2, 0.4)) < 1e-5);
        assert!(normal.distance(Vec3::new(0., 0.5, -1.).normalize()) < 1e-5);
    }

    #[test]
    fn exact_starting_reach_and_actual_ground_point() {
        let mut world = make_world();
        let origin = Vec3::new(7., 0.5, -4.);
        let toward_ground = Vec3::NEG_Y * 12.;
        let target = resolve(&mut world, origin, toward_ground, 0.5, ground(0., true))
            .target()
            .unwrap();
        assert_eq!(target.surface, ThawSurface::Ground);
        assert_eq!(target.world_xz, Vec2::new(7., -4.));
        assert_eq!(target.distance_m, 0.5);
        assert_eq!(target.point, Vec3::new(7., 0., -4.));
        assert_eq!(
            resolve(&mut world, origin, toward_ground, 0.4999, ground(0., true)),
            ContactOutcome::Miss
        );
        assert_eq!(
            resolve(&mut world, origin, Vec3::ZERO, 0.5, ground(0., true)),
            ContactOutcome::InvalidRay
        );
        assert_eq!(
            resolve(
                &mut world,
                origin,
                toward_ground,
                f32::NAN,
                ground(0., true)
            ),
            ContactOutcome::InvalidRay
        );
        let target = resolve(
            &mut world,
            Vec3::new(7., 5., -4.),
            toward_ground,
            6.,
            ground(0., true),
        )
        .target()
        .unwrap();
        assert!(target.distance_m >= 4.9999 && target.distance_m <= 5.0001);
    }

    #[test]
    fn actual_roof_snow_retains_local_id_not_ground_target() {
        let mut world = make_world();
        spawn(
            &mut world,
            mesh(roof(1.7).to_vec(), None),
            Some(SceneContactTag::SnowSurface(117)),
            true,
        );
        spawn(
            &mut world,
            mesh(roof(1.6).to_vec(), None),
            Some(SceneContactTag::SolidBlocker),
            true,
        );
        let target = resolve(
            &mut world,
            Vec3::new(0.1, 2., 0.1),
            Vec3::NEG_Y,
            0.5,
            ground(0., true),
        )
        .target()
        .unwrap();
        assert_eq!(target.surface, ThawSurface::Local(117));
        assert!((target.point.y - 1.7).abs() < 1e-6);
        assert_eq!(target.world_xz, Vec2::new(0.1, 0.1));
        assert!((target.distance_m - 0.3).abs() < 1e-6);
    }

    #[test]
    fn wall_blocks_far_roof_or_snow_and_bare_ground_blocks_below() {
        let mut world = make_world();
        spawn(
            &mut world,
            mesh(wall(0.3).to_vec(), None),
            Some(SceneContactTag::SolidBlocker),
            true,
        );
        spawn(
            &mut world,
            mesh(wall(0.45).to_vec(), None),
            Some(SceneContactTag::SnowSurface(222)),
            true,
        );
        assert_eq!(
            resolve(
                &mut world,
                Vec3::new(0.1, 0.1, 0.),
                Vec3::Z,
                0.5,
                ground(-2., true)
            ),
            ContactOutcome::Blocked
        );
        let mut world = make_world();
        spawn(
            &mut world,
            mesh(roof(-0.2).to_vec(), None),
            Some(SceneContactTag::SnowSurface(99)),
            true,
        );
        let outcome = resolve(
            &mut world,
            Vec3::new(0.1, 0.5, 0.1),
            Vec3::NEG_Y,
            1.,
            ground(0., false),
        );
        assert_eq!(outcome, ContactOutcome::BareTerrain);
        assert!(outcome.target().is_none());
    }

    #[test]
    fn discarded_animated_snow_skips_to_actual_next_visible_surface() {
        let mut world = make_world();
        let positions = wall(0.2).into_iter().chain(wall(0.4)).collect();
        spawn(
            &mut world,
            mesh(positions, Some(vec![0., 0., 0., 1., 1., 1.])),
            Some(SceneContactTag::ShaderVertexAlpha(51)),
            true,
        );
        // Earlier untagged/hidden meshes cannot become heat contacts.
        spawn(&mut world, mesh(wall(0.1).to_vec(), None), None, true);
        spawn(
            &mut world,
            mesh(wall(0.15).to_vec(), None),
            Some(SceneContactTag::SolidBlocker),
            false,
        );
        let origin = Vec3::new(0.1, 0.1, 0.);
        let target = resolve(&mut world, origin, Vec3::Z, 0.5, ground(-2., true))
            .target()
            .unwrap();
        assert_eq!(target.surface, ThawSurface::Local(51));
        assert!((target.distance_m - 0.4).abs() < 1e-6);
        assert_eq!(
            resolve(&mut world, origin, Vec3::Z, 0.3, ground(-2., true)),
            ContactOutcome::Miss
        );
    }

    #[test]
    fn scene_error_or_outside_or_invalid_ground_never_falls_back() {
        let mut world = make_world();
        let e = spawn(
            &mut world,
            mesh(roof(0.3).to_vec(), None),
            Some(SceneContactTag::ShaderVertexAlpha(11)),
            true,
        );
        let origin = Vec3::new(0.1, 0.5, 0.1);
        let outcome = resolve(&mut world, origin, Vec3::NEG_Y, 0.5, ground(0., true));
        assert_eq!(
            outcome,
            ContactOutcome::SceneUnavailable(SceneContactError::InvalidMesh(e))
        );
        assert!(outcome.target().is_none());
        let mut world = make_world();
        let origin = Vec3::new(0.1, 0.1, 0.);
        spawn(
            &mut world,
            mesh(wall(0.4).to_vec(), None),
            Some(SceneContactTag::SnowSurface(50)),
            true,
        );
        let bounded = |p: Vec2| {
            (p.y < 0.25).then_some(GroundSurface {
                height_m: -1.,
                snow_present: true,
            })
        };
        assert_eq!(
            resolve(&mut world, origin, Vec3::Z, 0.5, bounded),
            ContactOutcome::OutsidePatch
        );
        assert_eq!(
            resolve(&mut world, origin, Vec3::Z, 0.5, ground(f32::NAN, true)),
            ContactOutcome::InvalidTerrain
        );
    }
}
