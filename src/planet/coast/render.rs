//! Bounded local E108 water geometry. Neither water nor its optical waves
//! modify the authoritative bed, depth store, or collision. Active terrain
//! mesh revisions own exact partial water patches; a nearby active coarse
//! field may also own its actually FINISHED subpatches when fine LOD drops
//! them. Complete fields own their clipped local water.
use super::{CoastSpec, WaterTraversal, fx, water_sample, water_traversal};
use crate::{
    audio::ice_layers::LayerSet,
    balancing::Balancing,
    input::HudLines,
    planet::{
        depth_store::{DepthCell, Region},
        excavation::ExcavationWorld,
        grid::PlanetGrid,
        ice::IceWorld,
        patch::{CELL_M, PATCH_M, PatchBits, PatchKey, span_mask},
        volume_round::VolumeRound,
        volume_view::{VolumeFieldVisible, VolumeFineVisible},
    },
    preferences::Preferences,
    session::{GameState, LocalPlayer, Players, RoundSetup, SnapshotEpoch, types::HexId},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    math::{DVec2, DVec3},
    mesh::{Indices, PrimitiveTopology},
    pbr::{DistanceFog, ExtendedMaterial, FogFalloff, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use std::collections::{BTreeMap, BTreeSet};

/// Technical visual caps, not balance settings. Water rendering never scans
/// all 80 billion cells and never allocates a spherical ocean.
const NEAR_PATCH_CAP: usize = 96;
const COMPLETE_FIELD_CAP: usize = 24;
// A flight/camera LOD transition must not uncover a rectangular patch of
// an already cleared pond. Only nearby active coarse field owners may
// supply the missing exact FINISHED water, under the same overall patch cap.
const COARSE_FALLBACK_FIELD_CAP: usize = 8;
const COARSE_FALLBACK_M: f64 = 64.0;
const BUILDS_PER_FRAME: usize = 2;
// In a newly exposed view, even cheap negative depth probes have a frame
// budget. A published revision is probed once, not once per tick.
const PROBES_PER_FRAME: usize = NEAR_PATCH_CAP;
const COAST_VIEW_M: f64 = 650.0;
const COMPLETE_EDGE_M: f64 = 4.0;
const MIN_DRAW_DEPTH_M: f64 = 0.001;
const EPS: f64 = 1e-10;

type CoastMaterial = ExtendedMaterial<StandardMaterial, CoastExtension>;
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
struct CoastExtension {
    /// Time, motion preference, E226 local art weight, reserved.
    /// Geometry never oscillates.
    #[uniform(100)]
    params: Vec4,
}
impl MaterialExtension for CoastExtension {
    fn fragment_shader() -> ShaderRef {
        "shaders/coast_water.wesl".into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}
#[derive(Resource)]
struct CoastArt {
    water: Handle<CoastMaterial>,
}
fn setup(mut commands: Commands, mut materials: ResMut<Assets<CoastMaterial>>) {
    let water = materials.add(CoastMaterial {
        base: StandardMaterial {
            base_color: Color::srgba(0.13, 0.42, 0.48, 0.40),
            alpha_mode: AlphaMode::Blend,
            metallic: 0.0,
            perceptual_roughness: 0.23,
            cull_mode: None,
            double_sided: true,
            ..default()
        },
        extension: CoastExtension {
            params: Vec4::new(0., 0., crate::palette::e226_weight(), 0.),
        },
    });
    commands.insert_resource(CoastArt { water });
}
fn animate_material(
    time: Res<Time>,
    prefs: Option<Res<Preferences>>,
    art: Res<CoastArt>,
    mut materials: ResMut<Assets<CoastMaterial>>,
) {
    if let Some(mut material) = materials.get_mut(&art.water) {
        let motion = !prefs.as_ref().is_some_and(|p| p.reduced_motion);
        material.extension.params = Vec4::new(
            time.elapsed_secs() % 1000.0,
            if motion { 1.0 } else { 0.0 },
            crate::palette::e226_weight(),
            0.0,
        );
    }
}

#[derive(Clone, Copy)]
struct WetVertex {
    direction: DVec3,
    depth_m: f64,
}
struct WaterGeometry {
    anchor: DVec3,
    mesh: Mesh,
}
#[derive(Default)]
struct Builder {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    uv: Vec<[f32; 2]>,
    indices: Vec<u32>,
}
impl Builder {
    fn face(&mut self, spec: CoastSpec, anchor: DVec3, input: &[WetVertex]) {
        // Clip the wet polygon to actual sampled sea depth. The actual bed
        // still renders underneath and depth-tests against the transparent
        // water; no water height participates in a collision.
        let poly = clip_wet(input);
        if poly.len() < 3 {
            return;
        }
        let base = self.positions.len() as u32;
        for v in &poly {
            let body = v.direction * spec.sea_radius_m;
            self.positions.push((body - anchor).as_vec3().to_array());
            self.normals.push(v.direction.as_vec3().to_array());
            // Stable absolute body-space for wave normals through origin shifts.
            self.colors
                .push([body.x as f32, body.y as f32, body.z as f32, 1.0]);
            self.uv.push([v.depth_m as f32, 0.0]);
        }
        let reversed = (poly[1].direction - poly[0].direction)
            .cross(poly[2].direction - poly[0].direction)
            .dot(poly[0].direction)
            < 0.0;
        for i in 1..poly.len() - 1 {
            let b = base + i as u32;
            let c = b + 1;
            self.indices
                .extend(if reversed { [base, c, b] } else { [base, b, c] });
        }
    }
    fn finish(self, anchor: DVec3) -> Option<WaterGeometry> {
        if self.indices.is_empty() {
            return None;
        }
        Some(WaterGeometry {
            anchor,
            mesh: Mesh::new(
                PrimitiveTopology::TriangleList,
                RenderAssetUsages::default(),
            )
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.positions)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.colors)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_indices(Indices::U32(self.indices)),
        })
    }
}

/// Simple coast clip at zero depth (tiny offset avoids z-fighting at the
/// exact shoreline). A depth discontinuity in a still iced cell is never
/// allowed into this function.
fn clip_wet(input: &[WetVertex]) -> Vec<WetVertex> {
    let Some(&last) = input.last() else {
        return Vec::new();
    };
    let mut previous = last;
    let mut out = Vec::new();
    for &vertex in input {
        let old = previous.depth_m - MIN_DRAW_DEPTH_M;
        let new = vertex.depth_m - MIN_DRAW_DEPTH_M;
        if (old > 0.0) != (new > 0.0) {
            let t = (old / (old - new)).clamp(0.0, 1.0);
            let dir = previous
                .direction
                .lerp(vertex.direction, t)
                .normalize_or(vertex.direction);
            out.push(WetVertex {
                direction: dir,
                depth_m: MIN_DRAW_DEPTH_M,
            });
        }
        if new > 0.0 {
            out.push(vertex);
        }
        previous = vertex;
    }
    out
}

/// Great-circle Voronoi edge planes, inward facing. Clipping directions in
/// 3D guarantees no rendered triangle crosses to an unowned neighboring hex.
fn hex_planes(grid: &PlanetGrid, hex: HexId) -> Vec<DVec3> {
    let corners = grid.corners(hex);
    let center = grid.center(hex);
    (0..corners.len())
        .map(|i| {
            let mut n = corners[i]
                .cross(corners[(i + 1) % corners.len()])
                .normalize();
            if n.dot(center) < 0.0 {
                n = -n;
            }
            n
        })
        .collect()
}
fn clip_hex(mut poly: Vec<DVec3>, planes: &[DVec3]) -> Vec<DVec3> {
    for &n in planes {
        let Some(&last) = poly.last() else {
            return poly;
        };
        let mut prev = last;
        let mut dp = n.dot(prev);
        let mut next = Vec::new();
        for p in poly {
            let d = n.dot(p);
            if (dp >= 0.0) != (d >= 0.0) {
                let t = (dp / (dp - d)).clamp(0.0, 1.0);
                next.push(prev.lerp(p, t).normalize_or(p));
            }
            if d >= 0.0 {
                next.push(p);
            }
            prev = p;
            dp = d;
        }
        next.dedup_by(|a, b| a.distance_squared(*b) < EPS * EPS);
        poly = next;
    }
    poly
}
/// Bound the entire polygon's spherical cone, not only its center samples.
/// Protected starter area stays dry even when coast height is rebalanced.
fn touches_starter(spec: CoastSpec, dirs: &[DVec3]) -> bool {
    if dirs.is_empty() {
        return true;
    }
    let center = dirs
        .iter()
        .copied()
        .sum::<DVec3>()
        .normalize_or(spec.starter);
    let radius = dirs
        .iter()
        .map(|p| p.distance(center) * spec.reference_radius_m)
        .fold(0.0_f64, f64::max);
    center.distance(spec.starter) * spec.reference_radius_m - radius <= spec.protected_radius_m
}
fn depths(
    spec: CoastSpec,
    dirs: &[DVec3],
    ground: &impl Fn(DVec3) -> Option<f64>,
) -> Option<Vec<WetVertex>> {
    dirs.iter()
        .map(|&direction| {
            let bed = ground(direction)?;
            (bed.is_finite() && bed > 0.0).then_some(WetVertex {
                direction,
                depth_m: spec.sea_radius_m - bed,
            })
        })
        .collect()
}
fn partial_directions(grid: &PlanetGrid, key: PatchKey, region: Region) -> Vec<DVec3> {
    let (x, y) = region.global_xy(key);
    let side = f64::from(region.size) * CELL_M;
    // Small visual inset bounds projection/chord error at clear/unclear
    // cell edges. It is smaller than one gameplay cell and does not change
    // the cell ownership or heat accounting.
    let inset = (0.0001 + side * side / (4.0 * grid.radius())).min(side * 0.1);
    let lo = DVec2::new(f64::from(x), f64::from(y)) * CELL_M + DVec2::splat(inset);
    let hi = DVec2::new(f64::from(x), f64::from(y)) * CELL_M + DVec2::splat(side - inset);
    [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)]
        .into_iter()
        .map(|p| grid.from_local(key.hex, p))
        .collect()
}
fn split(region: Region) -> [Region; 4] {
    let s = region.size / 2;
    std::array::from_fn(|i| Region {
        x: region.x + (i % 2) as u8 * s,
        y: region.y + (i / 2) as u8 * s,
        size: s,
    })
}
struct PartialBuilder<'a, F: Fn(DVec3) -> Option<f64>> {
    grid: &'a PlanetGrid,
    key: PatchKey,
    valid: PatchBits,
    spec: CoastSpec,
    planes: Vec<DVec3>,
    ground: F,
    anchor: DVec3,
    mesh: Builder,
}
impl<F: Fn(DVec3) -> Option<f64>> PartialBuilder<'_, F> {
    /// Region is known by the actual depth store to have FINISHED state for
    /// every cell. Invalid field cells, protected area and mixed shoreline
    /// split conservatively; no testing of unedited cells is needed.
    fn region(&mut self, r: Region) {
        let mask = span_mask(i32::from(r.x), i32::from(r.x) + i32::from(r.size));
        let rows = &self.valid[r.y as usize..(r.y + r.size) as usize];
        if !rows.iter().any(|row| row & mask != 0) {
            return;
        }
        let all_valid = rows.iter().all(|row| row & mask == mask);
        if !all_valid {
            if r.size > 1 {
                for sub in split(r) {
                    self.region(sub);
                }
            }
            return;
        }
        let poly = clip_hex(partial_directions(self.grid, self.key, r), &self.planes);
        if poly.len() < 3 {
            return;
        }
        if touches_starter(self.spec, &poly) {
            if r.size > 1 && !poly.iter().all(|&d| self.spec.protected(d)) {
                for sub in split(r) {
                    self.region(sub);
                }
            }
            return;
        }
        let Some(values) = depths(self.spec, &poly, &self.ground) else {
            return;
        };
        let wet_count = values
            .iter()
            .filter(|v| v.depth_m > MIN_DRAW_DEPTH_M)
            .count();
        let center = poly.iter().copied().sum::<DVec3>().normalize_or(poly[0]);
        let Some(center_depth) = (self.ground)(center).map(|bed| self.spec.sea_radius_m - bed)
        else {
            return;
        };
        if r.size > 1
            && (wet_count > 0 && wet_count < values.len()
                || wet_count == 0 && center_depth > MIN_DRAW_DEPTH_M
                || wet_count == values.len() && center_depth <= MIN_DRAW_DEPTH_M)
        {
            for sub in split(r) {
                self.region(sub);
            }
            return;
        }
        self.mesh.face(self.spec, self.anchor, &values);
    }
}
/// Only real FINISHED regions in a partial patch. The identical field-valid
/// mask is used by excavation; rendering cannot create another clear cell.
fn build_partial(grid: &PlanetGrid, volume: &VolumeRound, key: PatchKey) -> Option<WaterGeometry> {
    let spec = CoastSpec::from_profile(&volume.profile, volume.relief.start_direction())?;
    let valid = ExcavationWorld::valid_mask(grid, key).ok()?;
    let local = DVec2::new(f64::from(key.x) + 0.5, f64::from(key.y) + 0.5) * PATCH_M;
    let anchor = grid.from_local(key.hex, local) * grid.radius();
    let mut builder = PartialBuilder {
        grid,
        key,
        valid,
        spec,
        planes: hex_planes(grid, key.hex),
        ground: |d| volume.relief.ground_radius(d),
        anchor,
        mesh: Builder::default(),
    };
    volume
        .excavation
        .depth()
        .visit_changed_regions(key, |region, cell| {
            if cell == DepthCell::FINISHED {
                builder.region(region);
            }
        });
    builder.mesh.finish(anchor)
}

fn wedge_point(a: DVec3, b: DVec3, c: DVec3, i: usize, j: usize, n: f64) -> DVec3 {
    let fi = i as f64 / n;
    let fj = j as f64 / n;
    (a * (1.0 - fi - fj) + b * fi + c * fj).normalize_or(a)
}
/// Entire cleared field can omit its now-empty patch store. Only visible
/// completed terrain backgrounds request these small, clipped local fans.
/// Shared subdivision count keeps adjacent completed hex edges continuous.
fn build_complete(grid: &PlanetGrid, volume: &VolumeRound, hex: HexId) -> Option<WaterGeometry> {
    if !volume.excavation.is_complete(hex) {
        return None;
    }
    let spec = CoastSpec::from_profile(&volume.profile, volume.relief.start_direction())?;
    let a = grid.center(hex);
    let corners = grid.corners(hex);
    let anchor = a * grid.radius();
    let n = ((grid.total_area_m2() / grid.len() as f64).sqrt() / COMPLETE_EDGE_M)
        .ceil()
        .clamp(8.0, 48.0) as usize;
    let mut mesh = Builder::default();
    for k in 0..corners.len() {
        let b = corners[k];
        let c = corners[(k + 1) % corners.len()];
        // Cache every vertex of this one wedge, rather than evaluating
        // procedural relief separately for each adjoining triangle.
        let mut points = vec![None; (n + 1) * (n + 1)];
        let idx = |i: usize, j: usize| i * (n + 1) + j;
        for i in 0..=n {
            for j in 0..=n - i {
                let direction = wedge_point(a, b, c, i, j, n as f64);
                if let Some(bed) = volume.relief.ground_radius(direction) {
                    if bed.is_finite() && bed > 0.0 {
                        points[idx(i, j)] = Some(WetVertex {
                            direction,
                            depth_m: spec.sea_radius_m - bed,
                        });
                    }
                }
            }
        }
        let mut face = |verts: [Option<WetVertex>; 3]| {
            let [Some(a), Some(b), Some(c)] = verts else {
                return;
            };
            let dirs = [a.direction, b.direction, c.direction];
            if !touches_starter(spec, &dirs) {
                mesh.face(spec, anchor, &[a, b, c]);
            }
        };
        for i in 0..n {
            for j in 0..n - i {
                face([
                    points[idx(i, j)],
                    points[idx(i + 1, j)],
                    points[idx(i, j + 1)],
                ]);
                if i + j + 2 <= n {
                    face([
                        points[idx(i + 1, j)],
                        points[idx(i + 1, j + 1)],
                        points[idx(i, j + 1)],
                    ]);
                }
            }
        }
    }
    mesh.finish(anchor)
}

#[derive(Component)]
pub(super) struct WaterSurface {
    pub(super) coarse_fallback: bool,
}
struct Entry {
    owner: Entity,
    entity: Option<Entity>, // empty meshes also memoized for this revision
}
#[derive(Default)]
struct CoarseFallback {
    // At most eight actual published nearby field revisions, refreshed only
    // when the camera travels half a patch or a field replaces its mesh.
    fields: Vec<(HexId, Entity)>,
    center: Option<DVec3>,
    patches: Vec<(PatchKey, Entity)>,
}
#[derive(Resource, Default)]
struct CoastViewState {
    epoch: Option<u64>,
    partial: BTreeMap<PatchKey, Entry>,
    complete: BTreeMap<HexId, Entry>,
    coarse: CoarseFallback,
}
fn patch_center(key: PatchKey) -> DVec2 {
    DVec2::new(f64::from(key.x) + 0.5, f64::from(key.y) + 0.5) * PATCH_M
}

fn nearby_coarse_patches(
    grid: &PlanetGrid,
    volume: &VolumeRound,
    direction: DVec3,
    fields: &[(HexId, Entity)],
) -> Vec<(PatchKey, Entity)> {
    let mut candidates = Vec::new();
    for &(hex, owner) in fields.iter().take(COARSE_FALLBACK_FIELD_CAP) {
        if volume.excavation.is_complete(hex) {
            continue;
        }
        let local = grid.to_local(hex, direction);
        // Sparse changed keys of the few already published nearby fields,
        // never the baseline's 80 billion cells or the global dirty stream.
        for key in volume.excavation.depth().changed_keys_in_hex(hex) {
            let distance = patch_center(key).distance_squared(local);
            if distance <= COARSE_FALLBACK_M * COARSE_FALLBACK_M {
                candidates.push((key, owner));
            }
        }
    }
    // Candidate metadata only, bounded by the local radius and field count.
    // Applying the surface budget here would permanently exclude a pond
    // behind 96 merely scratched (or fully exposed but high/dry) patches.
    candidates
}

fn merge_partial_owners(
    coarse: &[(PatchKey, Entity)],
    fine: impl Iterator<Item = (PatchKey, Entity)>,
) -> BTreeMap<PatchKey, (Entity, bool)> {
    let mut desired: BTreeMap<_, _> = coarse
        .iter()
        .map(|&(key, owner)| (key, (owner, true)))
        .collect();
    // Exactly one water owner per key. A published fine mesh wins;
    // switching LOD never layers two coplanar transparent water surfaces.
    desired.extend(fine.map(|(key, owner)| (key, (owner, false))));
    desired
}
fn clear_water(
    mut commands: Commands,
    mut state: ResMut<CoastViewState>,
    existing: Query<Entity, With<WaterSurface>>,
) {
    for e in &existing {
        commands.entity(e).try_despawn();
    }
    *state = CoastViewState::default();
}
fn spawn_mesh(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    art: &CoastArt,
    mesh: Option<WaterGeometry>,
    coarse_fallback: bool,
) -> Option<Entity> {
    let mesh = mesh?;
    Some(
        commands
            .spawn((
                Name::new("Freigelegtes Küstenwasser"),
                WaterSurface { coarse_fallback },
                Mesh3d(meshes.add(mesh.mesh)),
                MeshMaterial3d(art.water.clone()),
                AbsolutePosition(mesh.anchor),
                Transform::default(),
                Visibility::Inherited,
                NotShadowCaster,
                Pickable::IGNORE,
                DespawnOnExit(GameState::Playing),
            ))
            .id(),
    )
}
fn prune<K: Ord + Copy>(
    commands: &mut Commands,
    entries: &mut BTreeMap<K, Entry>,
    desired: &BTreeMap<K, Entity>,
) {
    entries.retain(|key, entry| {
        // Same-key revision swaps can take several frames to finish.
        // Removal is monotone within a snapshot epoch; old emitted water
        // is still a valid subset, and the replacement will atomically
        // retire it when its own mesh is ready. Remove immediately only
        // if the key is no longer desired (or on a snapshot reset).
        let keep = desired.contains_key(key);
        if !keep && let Some(e) = entry.entity {
            commands.entity(e).try_despawn();
        }
        keep
    });
}
fn remove_all(commands: &mut Commands, state: &mut CoastViewState) {
    for entry in state.partial.values().chain(state.complete.values()) {
        if let Some(e) = entry.entity {
            commands.entity(e).try_despawn();
        }
    }
    state.partial.clear();
    state.complete.clear();
    state.coarse = CoarseFallback::default();
}
fn sync_water(
    mut commands: Commands,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, With<MainCamera>>,
    epoch: Res<SnapshotEpoch>,
    fine: Query<(Entity, &VolumeFineVisible, &Visibility)>,
    fields: Query<(Entity, &VolumeFieldVisible, &Visibility)>,
    art: Res<CoastArt>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut state: ResMut<CoastViewState>,
) {
    if state.epoch != Some(epoch.0) {
        remove_all(&mut commands, &mut state);
        state.epoch = Some(epoch.0);
    }
    let Some(volume) = ice.volume() else {
        if !state.partial.is_empty() || !state.complete.is_empty() {
            remove_all(&mut commands, &mut state);
        }
        return;
    };
    let Ok(cam) = camera.single() else { return };
    let eye = origin.absolute(cam.translation);
    let mut complete: Vec<_> = fields
        .iter()
        .filter(|(_, f, vis)| {
            f.complete && **vis != Visibility::Hidden && volume.excavation.is_complete(f.hex)
        })
        .map(|(e, f, _)| {
            (
                f.hex,
                e,
                (grid.center(f.hex) * grid.radius() - eye).length_squared(),
            )
        })
        .filter(|t| t.2 <= COAST_VIEW_M * COAST_VIEW_M)
        .collect();
    complete.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
    complete.truncate(COMPLETE_FIELD_CAP);
    let full: BTreeSet<_> = complete.iter().map(|t| t.0).collect();
    let Some(direction) = eye.try_normalize() else {
        return;
    };
    let center = direction * grid.radius();
    let mut coarse_fields: Vec<_> = fields
        .iter()
        .filter(|(_, f, vis)| {
            !f.complete && **vis != Visibility::Hidden && !volume.excavation.is_complete(f.hex)
        })
        .map(|(owner, f, _)| {
            (
                f.hex,
                owner,
                (grid.center(f.hex) * grid.radius() - center).length_squared(),
            )
        })
        .filter(|t| t.2 <= COAST_VIEW_M * COAST_VIEW_M)
        .collect();
    coarse_fields.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
    coarse_fields.truncate(COARSE_FALLBACK_FIELD_CAP);
    let coarse_fields: Vec<_> = coarse_fields.into_iter().map(|(h, e, _)| (h, e)).collect();
    if state.coarse.fields != coarse_fields
        || state
            .coarse
            .center
            .is_none_or(|old| old.distance(center) >= PATCH_M * 0.5)
    {
        state.coarse.patches = nearby_coarse_patches(&grid, volume, direction, &coarse_fields);
        state.coarse.fields = coarse_fields;
        state.coarse.center = Some(center);
    }

    let owners = merge_partial_owners(
        &state.coarse.patches,
        fine.iter()
            .filter(|(_, p, vis)| {
                **vis != Visibility::Hidden
                    && !full.contains(&p.key.hex)
                    && volume.excavation.depth().patch_has_changes(p.key)
            })
            .map(|(e, p, _)| (p.key, e)),
    );
    let mut partial: Vec<_> = owners
        .into_iter()
        .filter(|(key, _)| !full.contains(&key.hex))
        .map(|(key, (e, coarse))| {
            let d2 = (grid.from_local(key.hex, patch_center(key)) * grid.radius() - eye)
                .length_squared();
            (key, e, coarse, d2)
        })
        .filter(|t| t.3 <= COAST_VIEW_M * COAST_VIEW_M)
        .collect();
    partial.sort_by(|a, b| a.3.total_cmp(&b.3).then(a.0.cmp(&b.0)));
    let wanted_partial = partial.iter().map(|&(key, e, _, _)| (key, e)).collect();
    let wanted_complete = complete.iter().map(|&(key, e, _)| (key, e)).collect();
    prune(&mut commands, &mut state.partial, &wanted_partial);
    prune(&mut commands, &mut state.complete, &wanted_complete);

    // Independent revision ownership, no stealing terrain or network dirty
    // queues. Water is regenerated only for changed visible mesh entities.
    let (mut builds, mut probes, mut wet) = (0, 0, 0);
    for (key, owner, coarse, _) in partial {
        if wet == NEAR_PATCH_CAP {
            // Only confirmed, actually published water occupies a slot.
            // Free a farther mesh if nearer water just displaced it; do
            // not forget an inexpensive negative verdict for this owner.
            if let Some(entity) = state.partial.get(&key).and_then(|e| e.entity) {
                state.partial.remove(&key);
                commands.entity(entity).try_despawn();
            }
            continue;
        }
        let prior = state.partial.get(&key);
        if prior.is_some_and(|entry| entry.owner == owner)
            || builds >= BUILDS_PER_FRAME
            || probes >= PROBES_PER_FRAME
        {
            wet += usize::from(prior.is_some_and(|entry| entry.entity.is_some()));
            continue;
        }
        probes += 1;
        let mut any_finished = false;
        volume
            .excavation
            .depth()
            .visit_changed_regions(key, |_, cell| any_finished |= cell == DepthCell::FINISHED);
        if !any_finished {
            if let Some(old) = state.partial.insert(
                key,
                Entry {
                    owner,
                    entity: None,
                },
            ) && let Some(e) = old.entity
            {
                commands.entity(e).try_despawn();
            }
            continue; // inexpensive negative result; no geometry work
        }
        let entity = spawn_mesh(
            &mut commands,
            &mut meshes,
            &art,
            build_partial(&grid, volume, key),
            coarse,
        );
        wet += usize::from(entity.is_some());
        if let Some(old) = state.partial.insert(key, Entry { owner, entity })
            && let Some(e) = old.entity
        {
            commands.entity(e).try_despawn();
        }
        builds += 1;
    }
    // Reserve a completed-field build even if the partial queue is busy,
    // but no more than one such large mesh per frame.
    for (hex, owner, _) in complete {
        if state
            .complete
            .get(&hex)
            .is_some_and(|entry| entry.owner == owner)
        {
            continue;
        }
        let entity = spawn_mesh(
            &mut commands,
            &mut meshes,
            &art,
            build_complete(&grid, volume, hex),
            false,
        );
        if let Some(old) = state.complete.insert(hex, Entry { owner, entity })
            && let Some(e) = old.entity
        {
            commands.entity(e).try_despawn();
        }
        break;
    }
}

/// The visual immersion belongs only to the actual local camera inside a
/// cleared water column. Preserve any pre-existing camera fog so leaving
/// the water, changing modes, or a new snapshot cannot tint the dry world.
#[derive(Component)]
pub(super) struct UnderwaterFog {
    previous: Option<DistanceFog>,
    bucket: u8,
}

fn submerged_camera_depth(grid: &PlanetGrid, volume: &VolumeRound, eye: DVec3) -> Option<f64> {
    let radius = eye.length();
    let dir = eye.try_normalize()?;
    let sea = volume.profile.radius_m + volume.profile.strata.relief.kueste_hoehe_m;
    if !radius.is_finite() || radius >= sea {
        return None;
    }
    let surface = volume.sample(grid, dir).ok()?;
    let water = water_sample(
        &volume.profile,
        volume.relief.start_direction(),
        dir,
        &surface,
    )?;
    (radius >= surface.ground_radius_m - 0.002 && radius < water.water_radius_m)
        .then_some(water.water_radius_m - radius)
}
fn restore_fog(commands: &mut Commands, entity: Entity, backup: &UnderwaterFog) {
    let mut entity = commands.entity(entity);
    if let Some(previous) = &backup.previous {
        entity.insert(previous.clone());
    } else {
        entity.remove::<DistanceFog>();
    }
    entity.remove::<UnderwaterFog>();
}
fn clear_underwater_view(
    mut commands: Commands,
    cameras: Query<(Entity, &UnderwaterFog), With<MainCamera>>,
) {
    for (entity, backup) in &cameras {
        restore_fog(&mut commands, entity, backup);
    }
}
fn underwater_view(
    mut commands: Commands,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    origin: Res<WorldOrigin>,
    cameras: Query<
        (
            Entity,
            &Transform,
            Option<&DistanceFog>,
            Option<&UnderwaterFog>,
        ),
        With<MainCamera>,
    >,
) {
    for (entity, transform, old, backup) in &cameras {
        let immersion = ice
            .volume()
            .and_then(|v| submerged_camera_depth(&grid, v, origin.absolute(transform.translation)));
        if let Some(depth) = immersion {
            // Small quantized update only when immersion visibly changes;
            // PBR fog adds no new fullscreen pass or terrain/material copy.
            let bucket = ((depth / 0.35).clamp(0.0, 1.0) * 12.).ceil().max(1.) as u8;
            if backup.is_some_and(|b| b.bucket == bucket) && old.is_some() {
                continue;
            }
            let strength = f32::from(bucket) / 12.;
            let fog = DistanceFog {
                color: Color::srgba(0.105, 0.31, 0.42, 0.35 + 0.52 * strength),
                directional_light_color: Color::NONE,
                directional_light_exponent: 8.,
                falloff: FogFalloff::Exponential {
                    density: 0.07 + 0.16 * strength,
                },
            };
            commands.entity(entity).insert((
                fog,
                UnderwaterFog {
                    previous: backup.map_or_else(|| old.cloned(), |b| b.previous.clone()),
                    bucket,
                },
            ));
        } else if let Some(backup) = backup {
            restore_fog(&mut commands, entity, backup);
        }
    }
}

const HUD_KEY: &str = "coast";
fn water_status(
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    local: Res<LocalPlayer>,
    players: Res<Players>,
    values: Res<Balancing>,
    mut hud: ResMut<HudLines>,
) {
    let state = (|| {
        let v = ice.volume()?;
        let p = players.get(local.0)?;
        if p.vehicle.is_some() {
            return None;
        }
        let radius = p.pose.pos.length();
        let dir = p.pose.pos.try_normalize()?;
        if radius >= v.profile.radius_m + v.profile.strata.relief.kueste_hoehe_m {
            return None;
        }
        let surface = v.sample(&grid, dir).ok()?;
        let water = water_sample(&v.profile, v.relief.start_direction(), dir, &surface);
        Some(water_traversal(water, radius, values.bewegung.augenhoehe_m))
    })()
    .unwrap_or(WaterTraversal::Dry);
    match state {
        WaterTraversal::Dry => hud.clear(HUD_KEY),
        WaterTraversal::Wading => {
            hud.set(HUD_KEY, "Schmelzwasser · fester Grund, Werkzeuge nutzbar")
        }
        WaterTraversal::Submerged => hud.set(HUD_KEY, "Unter Wasser · zum Ufer am Boden laufen"),
    }
}
pub struct CoastPlugin;
impl Plugin for CoastPlugin {
    fn build(&self, app: &mut App) {
        super::runoff_review::install(app);
        app.init_resource::<CoastViewState>()
            .add_plugins(MaterialPlugin::<CoastMaterial>::default())
            .add_systems(Startup, (setup, fx::assets))
            .add_systems(
                FixedUpdate,
                fx::spawn
                    .after(crate::fx::glacier::GlacierFxSet)
                    .in_set(LayerSet::Feedback)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(RoundSetup, (clear_water, clear_underwater_view))
            .add_systems(OnExit(GameState::Playing), clear_underwater_view)
            .add_systems(OnExit(GameState::Playing), |mut hud: ResMut<HudLines>| {
                hud.clear(HUD_KEY)
            })
            .add_systems(
                Update,
                (
                    sync_water,
                    animate_material,
                    water_status,
                    fx::animate,
                    underwater_view.after(crate::player::controller::ControllerSet).after(crate::planet::strategy_camera_runtime::StrategyCameraSet),
                )
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

#[cfg(test)]
#[path = "water_budget_test.rs"]
mod water_budget_test;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn underwater_camera_cleanup_restores_previous_or_absent_fog() {
        let mut app = App::new();
        app.add_systems(Update, clear_underwater_view);
        let previous = DistanceFog {
            color: Color::srgba(0.3, 0.4, 0.5, 0.6),
            ..default()
        };
        let prior = app
            .world_mut()
            .spawn((
                MainCamera,
                DistanceFog::default(),
                UnderwaterFog {
                    previous: Some(previous.clone()),
                    bucket: 12,
                },
            ))
            .id();
        let absent = app
            .world_mut()
            .spawn((
                MainCamera,
                DistanceFog::default(),
                UnderwaterFog {
                    previous: None,
                    bucket: 3,
                },
            ))
            .id();
        app.update();
        assert_eq!(
            app.world().get::<DistanceFog>(prior).unwrap().color,
            previous.color
        );
        assert!(app.world().get::<UnderwaterFog>(prior).is_none());
        assert!(app.world().get::<UnderwaterFog>(absent).is_none());
        assert!(app.world().get::<DistanceFog>(absent).is_none());
    }

    #[test]
    fn seeded_real_coast_water_survives_missing_fine_patch_owners() {
        use crate::{
            balancing::strata::{MaterialId, ToolFamily, WorldSeed},
            economy::ledger::Ledger,
            game::home_base::HomeBase,
            planet::excavation::VolumeHit,
            session::types::{Cause, HitShape, PlayerId, SurfaceHit},
            tools::thermal::ThermalHit,
        };
        let (values, Some(strata)) = Balancing::load_bundle(crate::balancing::PATH).unwrap() else {
            panic!("bundled coast profile")
        };
        let profile = strata.freeze(WorldSeed(42), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, values.welt.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut v = VolumeRound::new(profile, &grid, &home).unwrap();
        let shore =
            super::super::review::find_shore(&grid, &v, values.bewegung.augenhoehe_m).unwrap();
        let deep_bed = v.relief.ground_radius(shore.deep).unwrap();
        let same_eye = shore.deep * (deep_bed + values.bewegung.augenhoehe_m);
        assert!(submerged_camera_depth(&grid, &v, same_eye).is_none());

        // Exactly the checked isolated coast demo setup, not painted depth.
        let rate = MaterialId::ALL
            .into_iter()
            .map(|m| {
                let mat = v.profile.material(m);
                mat.waerme_pro_m3 / mat.efficiency(ToolFamily::Plasma)
            })
            .fold(0., f64::max);
        let radius_m = 6.2_f64;
        let energy_uj = (2.
            * std::f64::consts::PI
            * (radius_m + 0.1).powi(2)
            * v.profile.strata.verteilung.max_saeule_m
            * rate
            * 1e6)
            .ceil() as u64;
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj,
        };
        let hit = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: shore.center,
                    radius_m,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            },
            thermal,
        };
        let (_, receipt) = v
            .process(&grid, &values, &mut Ledger::default(), &[hit])
            .unwrap();
        assert!(receipt.is_some());
        assert!(submerged_camera_depth(&grid, &v, same_eye).is_some());
        assert!(
            submerged_camera_depth(
                &grid,
                &v,
                shore.dry * (v.relief.ground_radius(shore.dry).unwrap() + 1.)
            )
            .is_none()
        );
        assert!(submerged_camera_depth(&grid, &v, shore.deep * (grid.radius() + 100.)).is_none());
        // True generated wet patches can be identified without a render
        // camera or synthetic water mask; proof survives simulated LOD loss.
        let changed: Vec<_> = v.excavation.depth().changed_keys().collect();
        let wet: Vec<_> = changed
            .iter()
            .copied()
            .filter(|&key| build_partial(&grid, &v, key).is_some())
            .collect();
        assert!(wet.len() > 25 && wet.len() < NEAR_PATCH_CAP);
        let mut ecs = World::new();
        let field_ids: BTreeSet<_> = changed.iter().map(|p| p.hex).collect();
        let fields: Vec<_> = field_ids
            .iter()
            .copied()
            .map(|h| (h, ecs.spawn_empty().id()))
            .collect();
        let fallback = nearby_coarse_patches(&grid, &v, shore.center, &fields);
        assert!(fallback.len() <= NEAR_PATCH_CAP);
        let fine: BTreeMap<_, _> = wet
            .iter()
            .copied()
            .enumerate()
            .filter(|(index, _)| index % 3 != 0)
            .map(|(_, key)| (key, ecs.spawn_empty().id()))
            .collect();
        let desired = merge_partial_owners(&fallback, fine.iter().map(|(&k, &e)| (k, e)));
        assert!(desired.len() <= NEAR_PATCH_CAP);
        let mut inherited = 0;
        for key in wet {
            let (owner, coarse) = desired[&key];
            if let Some(&exact) = fine.get(&key) {
                assert_eq!((owner, coarse), (exact, false));
            } else {
                assert!(coarse);
                assert!(fields.contains(&(key.hex, owner)));
                inherited += 1;
            }
        }
        assert!(inherited >= 8, "visible wet squares with no fine owner");
        assert!(v.sample(&grid, shore.rim).unwrap().remaining_m > 0.);
        assert!(
            water_sample(
                &v.profile,
                v.relief.start_direction(),
                shore.rim,
                &v.sample(&grid, shore.rim).unwrap()
            )
            .is_none()
        );
    }

    #[test]
    fn one_cleared_cell_emits_only_its_local_inset_water() {
        let grid = PlanetGrid::new(2000.0, 10_000.0);
        let key = PatchKey {
            hex: HexId(20),
            x: 0,
            y: 0,
        };
        let region = Region {
            x: 5,
            y: 5,
            size: 1,
        };
        let spec = CoastSpec {
            reference_radius_m: 2000.0,
            sea_radius_m: 1998.5,
            starter: -grid.center(key.hex),
            protected_radius_m: 40.0,
        };
        let valid = ExcavationWorld::valid_mask(&grid, key).unwrap();
        let anchor = grid.center(key.hex) * grid.radius();
        let mut b = PartialBuilder {
            grid: &grid,
            key,
            valid,
            spec,
            planes: hex_planes(&grid, key.hex),
            ground: |_| Some(1997.0),
            anchor,
            mesh: Builder::default(),
        };
        b.region(region);
        let geometry = b.mesh.finish(anchor).unwrap();
        let pos = match geometry.mesh.attribute(Mesh::ATTRIBUTE_POSITION).unwrap() {
            bevy::mesh::VertexAttributeValues::Float32x3(p) => p,
            _ => panic!("positions"),
        };
        assert_eq!(pos.len(), 4);
        for p in pos {
            let body = geometry.anchor + DVec3::from_array(p.map(f64::from));
            let local = grid.to_local(key.hex, body);
            assert!(local.x >= 5.0 * CELL_M - 1e-5 && local.x <= 6.0 * CELL_M + 1e-5);
            assert!(local.y >= 5.0 * CELL_M - 1e-5 && local.y <= 6.0 * CELL_M + 1e-5);
            assert!((body.length() - spec.sea_radius_m).abs() < 1e-5);
        }
    }
    #[test]
    fn starter_and_dry_bed_emit_no_water_geometry() {
        let grid = PlanetGrid::new(2000.0, 10_000.0);
        let key = PatchKey {
            hex: HexId(20),
            x: 0,
            y: 0,
        };
        let spec = CoastSpec {
            reference_radius_m: 2000.0,
            sea_radius_m: 1998.5,
            starter: grid.center(key.hex),
            protected_radius_m: 40.0,
        };
        let mut b = PartialBuilder {
            grid: &grid,
            key,
            valid: ExcavationWorld::valid_mask(&grid, key).unwrap(),
            spec,
            planes: hex_planes(&grid, key.hex),
            ground: |_| Some(1997.0),
            anchor: DVec3::ZERO,
            mesh: Builder::default(),
        };
        b.region(Region::ROOT);
        assert!(b.mesh.finish(DVec3::ZERO).is_none());
        let dry = [WetVertex {
            direction: grid.center(key.hex),
            depth_m: -0.1,
        }; 3];
        assert!(clip_wet(&dry).is_empty());
    }
}
