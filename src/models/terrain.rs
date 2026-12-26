//! E71: deterministische Basaltformationen auf bereits vollständigem Boden.
//! Die Landmarke ist eine rein visuelle Orientierung, keine neue Eisfläche.
//! Das Delaunay-Feld, Rundenseed und gemeinsame Bauten bestimmen die Orte.
use crate::{
    game::home_base::HomeBase,
    models::registry::{ModelRegistry, ModelSlot},
    noise::hash_u32,
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{GameState, RoundInfo, SnapshotEpoch, types::HexId},
    supply::{gas::GasNetwork, placement::Buildings},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{
    camera::visibility::{VisibilityRange, VisibilitySystems},
    math::DVec3,
    prelude::*,
};
use std::collections::{BTreeMap, BTreeSet};

/// Renderergrenzen in Metern, unabhängig von der einstellbaren Weltgröße.
const LOD_START: f32 = 95.0;
const LOD_END: f32 = 130.0;
const FADE_START: f32 = 510.0;
const FADE_END: f32 = 650.0;
const PRELOAD_M: f64 = 760.0;
const RETAIN_M: f64 = 825.0;
const MAX_FORMATIONS: usize = 180;
const FOOTPRINT_M: f64 = 6.5;
/// Gemeinsamer freier Mittelbereich, auch für breite Fahrzeugspuren.
const CENTER_CLEAR_M: f64 = 13.0;
const BORDER_CLEAR_M: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motif {
    Twin,
    Ridge,
    Crescent,
}
impl Motif {
    const ALL: [Self; 3] = [Self::Twin, Self::Ridge, Self::Crescent];
    fn paths(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Twin => (
                "basalt_twin",
                "models/terrain/twin.glb",
                "basalt_twin_lod",
                "models/terrain/twin_lod.glb",
            ),
            Self::Ridge => (
                "basalt_ridge",
                "models/terrain/ridge.glb",
                "basalt_ridge_lod",
                "models/terrain/ridge_lod.glb",
            ),
            Self::Crescent => (
                "basalt_crescent",
                "models/terrain/crescent.glb",
                "basalt_crescent_lod",
                "models/terrain/crescent_lod.glb",
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Formation {
    hex: HexId,
    pos: DVec3,
    yaw: f32,
    motif: Motif,
}

#[derive(Component)]
struct RockGroup(Formation);
#[derive(Component, Clone, Copy)]
struct RockBand {
    far: bool,
}
#[derive(Resource, Default)]
struct TerrainCache {
    seed: Option<u64>,
    epoch: Option<u64>,
    candidates: Vec<Formation>,
    time: f32,
    completed: u32,
}

pub struct TerrainPlugin;
impl Plugin for TerrainPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<TerrainCache>()
            .add_systems(Startup, preload_assets)
            .add_systems(Update, landmarks.run_if(in_state(GameState::Playing)))
            // VisibilityRange is not inherited: tag the actual GLB mesh nodes,
            // not only their scene parent. The ranges overlap for dithered LOD.
            .add_systems(
                PostUpdate,
                attach_ranges.before(VisibilitySystems::CheckVisibility),
            );
        review::install(app);
    }
}

fn preload_assets(server: Res<AssetServer>, mut registry: ResMut<ModelRegistry>) {
    for motif in Motif::ALL {
        let (_, near, _, far) = motif.paths();
        registry.scene(&server, near);
        registry.scene(&server, far);
    }
}

fn edge_clearance(grid: &PlanetGrid, hex: HexId, dir: DVec3) -> f64 {
    let corners = grid.corners(hex);
    corners
        .iter()
        .enumerate()
        .map(|(i, &a)| {
            let b = corners[(i + 1) % corners.len()];
            dir.dot(a.cross(b).normalize()).clamp(-1.0, 1.0).asin() * grid.radius()
        })
        .fold(f64::INFINITY, f64::min)
}

/// The actual mesh bound is less than FOOTPRINT_M for all six GLBs. A
/// landmark is entirely inside its completed field, never an adjacent ice
/// rest, and away from the practical field-center / edge travel lanes.
fn deterministic_formation(grid: &PlanetGrid, hex: HexId, seed: u64) -> Option<Formation> {
    let code = hash_u32(hex.0 ^ (seed as u32) ^ (seed >> 32) as u32);
    if code % 4 != 0 {
        return None;
    }
    let corners = grid.corners(hex);
    let center = grid.center(hex);
    let i = (code as usize / 4) % corners.len();
    let t = 0.53 + 0.045 * f64::from(hash_u32(code.wrapping_add(1))) / f64::from(u32::MAX);
    let dir = center.lerp(corners[i], t).normalize();
    if grid.hex_at(dir) != hex
        || grid.to_local(hex, dir).length() < FOOTPRINT_M + CENTER_CLEAR_M
        || edge_clearance(grid, hex, dir) < FOOTPRINT_M + BORDER_CLEAR_M
    {
        return None;
    }
    let yaw = (hash_u32(code.wrapping_add(2)) as f32 / u32::MAX as f32) * std::f32::consts::TAU;
    let motif = Motif::ALL[(hash_u32(code.wrapping_add(3)) % 3) as usize];
    Some(Formation {
        hex,
        pos: dir * grid.radius(),
        yaw,
        motif,
    })
}

fn clear_of_infrastructure(
    f: Formation,
    gas: &GasNetwork,
    buildings: &Buildings,
    base: Option<&HomeBase>,
) -> bool {
    !gas.fields
        .iter()
        .any(|g| g.pos.distance(f.pos) < FOOTPRINT_M + 9.0)
        && !buildings
            .all
            .values()
            .any(|b| b.pos.distance(f.pos) < FOOTPRINT_M + 12.0)
        && !base.is_some_and(|b| b.reserves_surface(f.pos, FOOTPRINT_M + 7.0))
}

fn landmarks(
    mut commands: Commands,
    time: Res<Time>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    round: Res<RoundInfo>,
    epoch: Res<SnapshotEpoch>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, With<MainCamera>>,
    gas: Res<GasNetwork>,
    buildings: Res<Buildings>,
    base: Option<Res<HomeBase>>,
    mut cache: ResMut<TerrainCache>,
    existing: Query<(Entity, &RockGroup)>,
) {
    let Ok(cam) = camera.single() else {
        return;
    };
    let eye = origin.absolute(cam.translation);
    let geometry_changed =
        grid.is_changed() || cache.seed != Some(round.seed) || cache.epoch != Some(epoch.0);
    if geometry_changed {
        cache.candidates = grid
            .ids()
            .filter_map(|hex| deterministic_formation(&grid, hex, round.seed))
            .collect();
        cache.seed = Some(round.seed);
        cache.epoch = Some(epoch.0);
    }
    cache.time += time.delta_secs();
    let completed = ice.completed_count();
    if !geometry_changed && completed == cache.completed && cache.time < 0.24 {
        return;
    }
    cache.time = 0.;
    cache.completed = completed;
    // Keep already streamed instances slightly beyond preload. Both limits
    // are outside the final dither fade, so ordinary flight cannot reveal
    // newly allocated geometry at the culling boundary.
    let streamed: BTreeSet<_> = existing.iter().map(|(_, r)| r.0.hex).collect();
    let mut candidates: Vec<_> = cache
        .candidates
        .iter()
        .copied()
        .filter_map(|f| {
            if !ice.is_complete(f.hex) {
                return None;
            }
            let d = f.pos.distance(eye);
            let limit = if streamed.contains(&f.hex) {
                RETAIN_M
            } else {
                PRELOAD_M
            };
            if d > limit || !clear_of_infrastructure(f, &gas, &buildings, base.as_deref()) {
                return None;
            }
            Some((d, f))
        })
        .collect();
    candidates.sort_by(|(da, a), (db, b)| da.total_cmp(db).then_with(|| a.hex.cmp(&b.hex)));
    let mut wanted: BTreeMap<_, _> = candidates
        .into_iter()
        .take(MAX_FORMATIONS)
        .map(|(_, f)| (f.hex, f))
        .collect();
    for (entity, rock) in &existing {
        if wanted.get(&rock.0.hex).is_some_and(|f| *f == rock.0) {
            wanted.remove(&rock.0.hex);
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (_, f) in wanted {
        let rotation = Quat::from_rotation_arc(Vec3::Y, f.pos.normalize().as_vec3())
            * Quat::from_rotation_y(f.yaw);
        let (near_key, near, far_key, far) = f.motif.paths();
        commands.spawn((
            Name::new(format!("Basaltformation {:?} {}", f.motif, f.hex.0)),
            RockGroup(f),
            AbsolutePosition(f.pos),
            Transform::from_rotation(rotation),
            Visibility::Inherited,
            DespawnOnExit(GameState::Playing),
            children![
                (
                    RockBand { far: false },
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ModelSlot::new(near_key, near)
                ),
                (
                    RockBand { far: true },
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    ModelSlot::new(far_key, far)
                ),
            ],
        ));
    }
}

fn band_range(far: bool) -> VisibilityRange {
    if far {
        VisibilityRange {
            start_margin: LOD_START..LOD_END,
            end_margin: FADE_START..FADE_END,
            use_aabb: false,
        }
    } else {
        // Non-collision decoration fades out before the local camera can
        // enter it. Roads and field centers stay free without hiding rocks
        // far from both players due to a spectator's local camera.
        VisibilityRange {
            start_margin: 7.0..12.0,
            end_margin: LOD_START..LOD_END,
            use_aabb: false,
        }
    }
}
fn attach_ranges(
    mut commands: Commands,
    new_mesh: Query<Entity, Added<Mesh3d>>,
    parent: Query<&ChildOf>,
    band: Query<&RockBand>,
) {
    for mesh in &new_mesh {
        let mut current = mesh;
        // A GLB instance consists of slot -> WorldAssetRoot -> nodes -> mesh.
        // Never annotate other vehicles, planet meshes or tools.
        for _ in 0..12 {
            if let Ok(b) = band.get(current) {
                commands.entity(mesh).insert(band_range(b.far));
                break;
            }
            let Ok(p) = parent.get(current) else {
                break;
            };
            current = p.parent();
        }
    }
}

#[path = "terrain_review.rs"]
mod review;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::types::{Cause, HitShape, SurfaceHit};
    #[test]
    fn e71_formationen_deterministisch_feldinnen_und_korridore_frei() {
        for (r, area) in [
            (1000., 20000.),
            (2000., 10000.),
            (2000., 20000.),
            (1000., 10000.),
        ] {
            let grid = PlanetGrid::new(r, area);
            let mut motifs = [0; 3];
            for hex in grid.ids() {
                let a = deterministic_formation(&grid, hex, 0xd731_a53d_a682);
                assert_eq!(a, deterministic_formation(&grid, hex, 0xd731_a53d_a682));
                if let Some(f) = a {
                    assert_eq!(grid.hex_at(f.pos), hex);
                    assert!((f.pos.length() - grid.radius()).abs() < 1e-8);
                    let dir = f.pos.normalize();
                    assert!(edge_clearance(&grid, hex, dir) >= FOOTPRINT_M + BORDER_CLEAR_M);
                    assert!(grid.to_local(hex, dir).length() >= FOOTPRINT_M + CENTER_CLEAR_M);
                    motifs[Motif::ALL.iter().position(|m| *m == f.motif).unwrap()] += 1;
                }
            }
            assert!(motifs.iter().all(|n| *n > 0), "{r}/{area}: {motifs:?}");
            assert!(motifs.iter().sum::<usize>() < grid.len() / 2);
        }
        let tiny = PlanetGrid::new(0.5, 0.25);
        assert!(
            tiny.ids()
                .all(|id| deterministic_formation(&tiny, id, 123).is_none())
        );
    }
    #[test]
    fn e71_eisreste_und_infrastruktur_bleiben_frei() {
        let grid = PlanetGrid::new(2000., 10000.);
        let f = grid
            .ids()
            .find_map(|hex| deterministic_formation(&grid, hex, 123))
            .unwrap();
        let mut ice = IceWorld::new(&grid, 98.0);
        // No formation is eligible on a partial, still playable field.
        assert!(!ice.is_complete(f.hex));
        let p = grid.center(f.hex);
        ice.apply(
            &grid,
            &[SurfaceHit {
                cause: Cause::Dev,
                shape: HitShape::Disc {
                    center: p,
                    radius_m: 1.0,
                },
                thermal: None,
                max_area_m2: None,
            }],
        );
        assert!(!ice.is_complete(f.hex));
        let mut base = HomeBase::default();
        base.enabled = true;
        base.initialized = true;
        base.anchor = f.pos.normalize();
        base.radius_m = grid.radius();
        base.forward = base.anchor.any_orthonormal_vector();
        assert!(!clear_of_infrastructure(
            f,
            &GasNetwork::default(),
            &Buildings::default(),
            Some(&base)
        ));
        assert!(clear_of_infrastructure(
            f,
            &GasNetwork::default(),
            &Buildings::default(),
            None
        ));
    }
    #[test]
    fn e71_lod_blendet_am_selben_abstand_und_laed_vor_dem_sichtbereich() {
        let near = band_range(false);
        let far = band_range(true);
        assert_eq!(near.end_margin, far.start_margin);
        assert!(near.start_margin.end < near.end_margin.start);
        assert!(far.end_margin.end < PRELOAD_M as f32);
        assert!(PRELOAD_M < RETAIN_M);
        assert!(!near.use_aabb && !far.use_aabb);
    }
}
