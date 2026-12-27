//! E203 – short cosmetic fracture and downhill meltwater on the real E97
//! surface. The existing E110 confirmed receipt is our only event source.
//! No gameplay pieces, additional removal, collisions, heat, credits, or
//! hydrology/terrain state are created. E108 remains the water authority.
use crate::{
    audio::ice_layers::{ConfirmedLayerEvents, LayerContact, LayerSet},
    balancing::strata::MaterialId,
    fx::ice_layers::{FADE_STEPS, fx_limits, pulse_bin, shard},
    planet::{
        coast::water_sample,
        grid::PlanetGrid,
        ice::IceWorld,
        patch::CELL_M,
        volume_round::{VolumeRound, VolumeSurfaceSample},
    },
    preferences::Preferences,
    session::{GameState, SnapshotEpoch, types::Cause},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    math::DVec3,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::{collections::BTreeSet, sync::Arc};

// Presentation budgets only; no physical material, volume or flow tuning.
const MAX_EFFECTS: usize = 12;
const MAX_CONTACT_CANDIDATES: usize = 2;
const GROUP_INTERVAL_S: f64 = 0.32;
const NEIGHBOR_STEP_M: f64 = CELL_M * 2.0;
const MIN_RIM_RISE_M: f64 = 0.16;
const MIN_ICE_STEP_M: f64 = 0.12;
const MIN_DIRECT_M3: f64 = 0.0008;
const PATH_STEP_M: f64 = 0.10;
const MAX_PATH_STEPS: usize = 5;
const PATH_SAMPLE_M: f64 = CELL_M * 0.45;
const RAIL_M: f64 = 0.024;
const LIFT_M: f64 = 0.014;
const MIN_DOWN_M: f64 = 0.003;
const MAX_BACK_RISE_M: f64 = 0.0008;
const FALL_GAP_M: f64 = 0.04;
const MIN_FALL_DROP_M: f64 = 0.12;
const RANGE_M: f64 = 75.;

/// The glacier shares the existing coastal third of the local graphics
/// budget. Both callers use this exact reservation, including Off/Low.
pub(crate) fn reserved_slots(cap: usize) -> usize {
    (cap / 8).min(MAX_EFFECTS)
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct GlacierFxSet;

/// Ownership is reported only for actual emitted pieces of this receipt.
/// E110 still owns material audio/vapour; E108 still owns water/steam. Its
/// normal tiny runoff is suppressed only if a real larger E203 path exists.
#[derive(Resource, Default)]
pub(crate) struct GlacierClaims {
    seq: Option<u64>,
    fracture: BTreeSet<(Cause, MaterialId)>,
    runoff: BTreeSet<Cause>,
}
impl GlacierClaims {
    pub(crate) fn owns_fracture(&self, seq: u64, c: &LayerContact) -> bool {
        self.seq == Some(seq) && self.fracture.contains(&(c.cause, c.material))
    }
    pub(crate) fn owns_runoff(&self, seq: u64, cause: Cause) -> bool {
        self.seq == Some(seq) && self.runoff.contains(&cause)
    }
}

#[derive(Clone, Copy, Debug)]
struct Column {
    dir: DVec3,
    surface: VolumeSurfaceSample,
    water: Option<f64>,
}
impl Column {
    fn support(self) -> f64 {
        self.water.unwrap_or(self.surface.outer_radius_m)
    }
    fn dry(self) -> bool {
        self.surface.material.is_none() && self.surface.remaining_m == 0. && self.water.is_none()
    }
    fn valid(self) -> bool {
        self.dir.is_finite()
            && self.surface.outer_radius_m.is_finite()
            && self.surface.ground_radius_m.is_finite()
            && self.surface.outer_radius_m > 0.
            && self.surface.ground_radius_m > 0.
            && self.surface.remaining_m.is_finite()
            && self.surface.removed_m.is_finite()
            && self.support().is_finite()
            && self.support() > 0.
    }
}
fn column(grid: &PlanetGrid, volume: &VolumeRound, dir: DVec3) -> Option<Column> {
    let dir = dir.try_normalize()?;
    if dir.distance(volume.relief.start_direction()) * grid.radius()
        <= volume.profile.strata.relief.start_korridor_radius_m
    {
        return None;
    }
    let surface = volume.sample(grid, dir).ok()?;
    let water = water_sample(
        &volume.profile,
        volume.relief.start_direction(),
        dir,
        &surface,
    )
    .map(|w| w.water_radius_m);
    let c = Column {
        dir,
        surface,
        water,
    };
    c.valid().then_some(c)
}
fn offset(dir: DVec3, heading: DVec3, meters: f64, radius: f64) -> DVec3 {
    (dir + heading * (meters / radius)).normalize_or(dir)
}
fn directions(dir: DVec3) -> [DVec3; 8] {
    let a = dir.any_orthonormal_vector();
    let b = dir.cross(a);
    std::array::from_fn(|i| {
        let angle = i as f64 * std::f64::consts::TAU / 8.;
        a * angle.cos() + b * angle.sin()
    })
}
fn confirmed_source(grid: &PlanetGrid, v: &VolumeRound, c: &LayerContact) -> Option<Column> {
    if c.cause == Cause::Dev
        || !c.direct_m3.is_finite()
        || !c.patch_m3.is_finite()
        || c.patch_m3 < MIN_DIRECT_M3
        || c.direct_m3 < c.patch_m3 * (1. - 1e-8)
    {
        return None;
    }
    let source = column(grid, v, c.position.try_normalize()?)?;
    if source.surface.removed_m <= 0.
        || (c.position.length() - source.surface.outer_radius_m).abs() > 0.05
    {
        return None;
    }
    Some(source)
}

#[derive(Clone, Copy, Debug)]
struct Rim {
    at: DVec3,
    downhill: DVec3,
    up: DVec3,
    material: MaterialId,
    rise_m: f64,
}
/// A real positive adjacent ice-thickness discontinuity, not an arbitrary
/// natural bed slope and never a theoretical unsupported ceiling.
fn rim_with(
    source: Column,
    radius: f64,
    mut read: impl FnMut(DVec3) -> Option<Column>,
) -> Option<Rim> {
    if source.surface.removed_m <= 0. || source.water.is_some() {
        return None;
    }
    let mut best: Option<Rim> = None;
    for heading in directions(source.dir) {
        let dir = offset(source.dir, heading, NEIGHBOR_STEP_M, radius);
        let Some(high) = read(dir) else { continue };
        let Some(material) = high.surface.material else {
            continue;
        };
        if material == MaterialId::Snow {
            continue;
        }
        let rise = high.surface.outer_radius_m - source.surface.outer_radius_m;
        let ice_step = high.surface.remaining_m - source.surface.remaining_m;
        if rise < MIN_RIM_RISE_M || ice_step < MIN_ICE_STEP_M {
            continue;
        }
        // Use the actually lower side of the lip with its upper rim height.
        // The visual piece starts above the measured support, then falls down
        // that real face rather than flying sideways through uncut ice.
        let up = source.dir;
        let at = source.dir * high.surface.outer_radius_m;
        let rim = Rim {
            at,
            downhill: -heading,
            up,
            material,
            rise_m: rise,
        };
        if best.is_none_or(|old| rise > old.rise_m) {
            best = Some(rim);
        }
    }
    best
}

#[derive(Clone, Copy, Debug)]
struct Row {
    center: DVec3,
    left: DVec3,
    right: DVec3,
}
#[derive(Clone, Debug)]
struct Flow {
    rows: Vec<Row>,
    waterfall: bool,
    reaches_water: bool,
}
impl Flow {
    fn centerline(&self) -> Arc<[DVec3]> {
        self.rows
            .iter()
            .map(|r| r.center)
            .collect::<Vec<_>>()
            .into()
    }
    fn length(&self) -> f64 {
        self.rows
            .windows(2)
            .map(|w| w[0].center.distance(w[1].center))
            .sum()
    }
}
fn rail_dirs(dir: DVec3, side: DVec3, radius: f64) -> [DVec3; 3] {
    let side = side
        .reject_from_normalized(dir)
        .normalize_or(dir.any_orthonormal_vector());
    [
        offset(dir, -side, RAIL_M, radius),
        dir,
        offset(dir, side, RAIL_M, radius),
    ]
}
fn surface_row(cols: [Column; 3]) -> Row {
    Row {
        left: cols[0].dir * (cols[0].support() + LIFT_M),
        center: cols[1].dir * (cols[1].support() + LIFT_M),
        right: cols[2].dir * (cols[2].support() + LIFT_M),
    }
}
fn row_read(
    dir: DVec3,
    side: DVec3,
    radius: f64,
    read: &mut impl FnMut(DVec3) -> Option<Column>,
) -> Option<[Column; 3]> {
    let [a, b, c] = rail_dirs(dir, side, radius);
    Some([read(a)?, read(b)?, read(c)?])
}
/// Follow short, genuinely descending, fully exposed dry support. Every
/// center and both rails are checked more densely than half a reference cell.
/// No path is continued through remaining ice, uphill humps, or dry borders.
fn dry_path_with(
    source: Column,
    heading: DVec3,
    radius: f64,
    mut read: impl FnMut(DVec3) -> Option<Column>,
) -> Option<Flow> {
    if !source.dry() {
        return None;
    }
    let side = heading.cross(source.dir).try_normalize()?;
    let first = row_read(source.dir, side, radius, &mut read)?;
    if !first.iter().all(|c| c.dry()) {
        return None;
    }
    let mut rows = vec![surface_row(first)];
    let mut current = source.support();
    let mut reaches_water = false;
    let mut total_drop = 0.;
    let samples = (PATH_STEP_M / PATH_SAMPLE_M).ceil() as usize;
    for step in 0..MAX_PATH_STEPS {
        let mut segment = Vec::new();
        let mut end = current;
        let mut valid = true;
        let mut wet = false;
        // No nearly flat or uphill extension is published just because the
        // next arbitrary sample is wet. Stop at the first unverified section.
        for i in 1..=samples {
            let distance = PATH_STEP_M * (step as f64 + i as f64 / samples as f64);
            let dir = offset(source.dir, heading, distance, radius);
            let Some(cols) = row_read(dir, side, radius, &mut read) else {
                valid = false;
                break;
            };
            if !cols.iter().all(|c| c.dry() || c.water.is_some()) {
                valid = false;
                break;
            }
            let center = cols[1].support();
            if center > end + MAX_BACK_RISE_M {
                valid = false;
                break;
            }
            // Avoid a sudden unsupported vertical strip masquerading as
            // runoff. A real open drop into water has its own waterfall plan.
            if end - center > 0.045 {
                valid = false;
                break;
            }
            end = center;
            segment.push(surface_row(cols));
            if cols[1].water.is_some() {
                wet = true;
                break;
            }
        }
        if !valid || segment.is_empty() || current - end < MIN_DOWN_M {
            break;
        }
        total_drop += current - end;
        current = end;
        rows.extend(segment);
        if wet {
            reaches_water = true;
            break;
        }
    }
    let flow = Flow {
        rows,
        waterfall: false,
        reaches_water,
    };
    (flow.rows.len() >= 4 && total_drop >= MIN_DOWN_M && flow.length() > 0.055).then_some(flow)
}
/// One true short free-fall ending at an actually exposed water surface.
/// Locate the last high shoulder on the checked route; straight open-air
/// sheet/ribbon must clear all intervening actual center/side supports.
fn fall_with(
    source: Column,
    heading: DVec3,
    radius: f64,
    mut read: impl FnMut(DVec3) -> Option<Column>,
) -> Option<Flow> {
    if source.water.is_some() {
        return None;
    }
    let side = heading.cross(source.dir).try_normalize()?;
    let step = PATH_SAMPLE_M;
    let count = (0.30 / step).ceil() as usize;
    let mut points = Vec::with_capacity(count + 1);
    for i in 0..=count {
        let dir = offset(source.dir, heading, step * i as f64, radius);
        let cols = row_read(dir, side, radius, &mut read)?;
        points.push(cols);
        if cols.iter().all(|c| c.water.is_some()) {
            break;
        }
    }
    let end = points.len().checked_sub(1)?;
    if end < 2 || !points[end].iter().all(|c| c.water.is_some()) {
        return None;
    }
    let level = points[end][1].support();
    if source.support() - level < MIN_FALL_DROP_M {
        return None;
    }
    // Last measured high shoulder before the water. Start at its actual
    // radius; never let a free-fall span pass through a remaining ice lip.
    for start in (0..end - 1).rev() {
        if start > 6 {
            continue;
        }
        // The last high shoulder must be connected to the confirmed source.
        // Do not jump a ridge or choose a separate downstream ice block.
        if points[..=start].windows(2).any(|p| {
            let delta = p[1][1].support() - p[0][1].support();
            !(-0.045..=MAX_BACK_RISE_M).contains(&delta)
        }) {
            continue;
        }
        let top = points[start][1].support();
        if top > source.support() + MAX_BACK_RISE_M {
            continue;
        }
        if top - level < MIN_FALL_DROP_M {
            continue;
        }
        let top_row = surface_row(points[start]);
        let bottom_row = surface_row(points[end]);
        let mut rows = Vec::with_capacity(end - start + 1);
        let mut free = false;
        let mut valid = true;
        for j in start..=end {
            let t = (j - start) as f64 / (end - start) as f64;
            // Body-space straight sheet with a small gravity-like easing;
            // the actual support tests, not the artwork, authorize its path.
            let fraction = t * t;
            let cols = points[j];
            let left_r = top_row.left.length()
                + (bottom_row.left.length() - top_row.left.length()) * fraction;
            let center_r = top_row.center.length()
                + (bottom_row.center.length() - top_row.center.length()) * fraction;
            let right_r = top_row.right.length()
                + (bottom_row.right.length() - top_row.right.length()) * fraction;
            let heights = [left_r, center_r, right_r];
            for k in 0..3 {
                let gap = heights[k] - cols[k].support();
                if gap < LIFT_M - 0.001 {
                    valid = false;
                    break;
                }
                if j > start && j < end && gap >= FALL_GAP_M {
                    free = true;
                }
            }
            if !valid {
                break;
            }
            rows.push(Row {
                left: cols[0].dir * left_r,
                center: cols[1].dir * center_r,
                right: cols[2].dir * right_r,
            });
        }
        if valid && free && rows.len() >= 3 {
            return Some(Flow {
                rows,
                waterfall: true,
                reaches_water: true,
            });
        }
    }
    None
}
fn flow_with(
    source: Column,
    radius: f64,
    mut read: impl FnMut(DVec3) -> Option<Column>,
) -> Option<Flow> {
    if source.water.is_some() || source.surface.removed_m <= 0. {
        return None;
    }
    // Rank eight adjacent headings by real drop; only two candidates may
    // build a route. Test a genuine wet endpoint before ordinary dry runoff.
    let mut ranked = Vec::new();
    for heading in directions(source.dir) {
        let mut candidate: Option<(f64, bool)> = None;
        for distance in [PATH_STEP_M * 1.25, PATH_STEP_M * 2.5] {
            let dir = offset(source.dir, heading, distance, radius);
            let Some(target) = read(dir) else {
                continue;
            };
            let entry = (source.support() - target.support(), target.water.is_some());
            if entry.0 >= MIN_DOWN_M
                && candidate
                    .is_none_or(|old| (entry.1 && !old.1) || (entry.1 == old.1 && entry.0 > old.0))
            {
                candidate = Some(entry);
            }
        }
        if let Some((drop, wet)) = candidate {
            ranked.push((heading, drop, wet));
        }
    }
    ranked.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.total_cmp(&a.1)));
    for (heading, _, wet) in ranked.into_iter().take(2) {
        if wet && let Some(fall) = fall_with(source, heading, radius, &mut read) {
            return Some(fall);
        }
        if let Some(path) = dry_path_with(source, heading, radius, &mut read) {
            return Some(path);
        }
    }
    None
}

#[derive(Resource)]
struct Art {
    shard: Handle<Mesh>,
    shard_materials: [Handle<StandardMaterial>; 8],
    water: [Handle<StandardMaterial>; FADE_STEPS],
    bead: Handle<Mesh>,
    bead_material: Handle<StandardMaterial>,
}
fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let colors = [
        (202, 222, 231),
        (133, 193, 218),
        (105, 158, 186),
        (76, 136, 188),
        (65, 84, 108),
        (163, 218, 230),
        (120, 139, 145),
        (139, 151, 195),
    ];
    let shard_materials = std::array::from_fn(|i| {
        let (r, g, b) = colors[i];
        materials.add(StandardMaterial {
            base_color: Color::srgb_u8(r, g, b),
            perceptual_roughness: 0.43,
            reflectance: 0.44,
            metallic: 0.,
            ..default()
        })
    });
    let water = std::array::from_fn(|i| {
        materials.add(StandardMaterial {
            base_color: Color::srgba(0.20, 0.61, 0.67, 0.60 * i as f32 / (FADE_STEPS - 1) as f32),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 0.20,
            reflectance: 0.56,
            cull_mode: None,
            ..default()
        })
    });
    let bead_material = materials.add(StandardMaterial {
        base_color: Color::srgb(0.52, 0.80, 0.83),
        perceptual_roughness: 0.18,
        reflectance: 0.60,
        ..default()
    });
    commands.insert_resource(Art {
        shard: meshes.add(shard()),
        shard_materials,
        water,
        bead: meshes.add(Sphere::new(1.).mesh().uv(8, 5)),
        bead_material,
    });
}
/// Compact true-space ribbon, one mesh per bounded transient. All vertices
/// are reconstructed from the checked center/rails, not a floating plane.
fn ribbon(flow: &Flow) -> (DVec3, Mesh) {
    let anchor = flow.rows[0].center;
    let mut positions = Vec::with_capacity(flow.rows.len() * 3);
    let mut normals = Vec::with_capacity(flow.rows.len() * 3);
    let mut colors = Vec::with_capacity(flow.rows.len() * 3);
    let mut indices = Vec::new();
    for (i, row) in flow.rows.iter().enumerate() {
        let tangent = if i + 1 < flow.rows.len() {
            flow.rows[i + 1].center - row.center
        } else {
            row.center - flow.rows[i - 1].center
        };
        let across = row.right - row.left;
        let up = row.center.normalize_or(DVec3::Y);
        let mut normal = tangent.cross(across).normalize_or(up);
        if normal.dot(up) < 0. {
            normal = -normal;
        }
        let phase = i as f32 / (flow.rows.len() - 1) as f32;
        let taper = (phase * 7.).clamp(0.18, 1.) * ((1. - phase) * 6.).clamp(0.20, 1.);
        for (p, a) in [(row.left, 0.04_f32), (row.center, 1.), (row.right, 0.04)] {
            positions.push((p - anchor).as_vec3().to_array());
            normals.push(normal.as_vec3().to_array());
            colors.push([1., 1., 1., a * taper]);
        }
        if i > 0 {
            let a = (i as u32 - 1) * 3;
            for k in 0..2 {
                let j = a + k;
                indices.extend([j, j + 1, j + 3, j + 1, j + 4, j + 3]);
            }
        }
    }
    let mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_indices(Indices::U32(indices));
    (anchor, mesh)
}
#[derive(Clone, Debug)]
enum Motion {
    Fragment {
        start: DVec3,
        velocity: DVec3,
        up: DVec3,
        size: f32,
    },
    Ribbon,
    Drop {
        path: Arc<[DVec3]>,
        size: f32,
    },
}
#[derive(Component)]
struct GlacierVisual {
    motion: Motion,
    contact: LayerContact,
    age: f32,
    life: f32,
}
#[derive(Resource, Default)]
struct Cursor {
    epoch: Option<u64>,
    seq: Option<u64>,
    next_s: f64,
}
impl Cursor {
    fn accepts(&mut self, epoch: u64, seq: Option<u64>, now: f64) -> bool {
        if self.epoch != Some(epoch) {
            self.epoch = Some(epoch);
            self.seq = seq;
            self.next_s = 0.;
            return false;
        }
        let Some(seq) = seq else {
            return false;
        };
        if self.seq.is_some_and(|old| seq <= old) {
            return false;
        }
        self.seq = Some(seq);
        now.is_finite() && now >= self.next_s
    }
}
fn fragment_size(amount: f64, rise: f64, i: usize) -> f32 {
    (amount.cbrt() * 0.72).min(rise * 0.55).clamp(0.035, 0.22) as f32 * (1. - 0.18 * i as f32)
}
fn emit_fragment(
    commands: &mut Commands,
    art: &Art,
    origin: DVec3,
    rim: Rim,
    contact: &LayerContact,
    seq: u64,
    i: usize,
) {
    let size = fragment_size(contact.patch_m3, rim.rise_m, i);
    let lateral = rim
        .downhill
        .cross(rim.up)
        .normalize_or(rim.up.any_orthonormal_vector());
    let offset = (i as f64 - 0.6) * f64::from(size) * 0.45;
    let start = rim.at
        + rim.up * f64::from(size * 0.92)
        + rim.downhill * f64::from(size * 0.42)
        + lateral * offset;
    let velocity = rim.downhill * (0.30 + 0.12 * i as f64) + rim.up * 0.20 + lateral * offset * 1.5;
    let angle = (seq.wrapping_add(i as u64 * 61) % 97) as f32 / 97. * std::f32::consts::TAU;
    commands.spawn((
        Name::new("E203 schmelzende Gletscherkante – dekorativ"),
        GlacierVisual {
            motion: Motion::Fragment {
                start,
                velocity,
                up: rim.up,
                size,
            },
            contact: *contact,
            age: 0.,
            life: 0.82,
        },
        Mesh3d(art.shard.clone()),
        MeshMaterial3d(art.shard_materials[rim.material.index()].clone()),
        AbsolutePosition(start),
        Transform::from_translation(render_translation(start, origin))
            .with_rotation(
                Quat::from_rotation_arc(Vec3::Y, rim.up.as_vec3()) * Quat::from_rotation_y(angle),
            )
            .with_scale(Vec3::splat(size)),
        NotShadowCaster,
        Pickable::IGNORE,
        DespawnOnExit(GameState::Playing),
    ));
}
fn emit_flow(
    commands: &mut Commands,
    art: &Art,
    meshes: &mut Assets<Mesh>,
    origin: DVec3,
    flow: &Flow,
    contact: &LayerContact,
    drop: bool,
) {
    let (at, mesh) = ribbon(flow);
    let life = if flow.waterfall {
        1.05
    } else if flow.reaches_water {
        1.2
    } else {
        1.3
    };
    commands.spawn((
        Name::new(if flow.waterfall {
            "E203 kurzer echter Gefällesturz"
        } else {
            "E203 Schmelzwasserrinne"
        }),
        GlacierVisual {
            motion: Motion::Ribbon,
            contact: *contact,
            age: 0.,
            life,
        },
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(art.water[0].clone()),
        AbsolutePosition(at),
        Transform::from_translation(render_translation(at, origin)),
        NotShadowCaster,
        Pickable::IGNORE,
        DespawnOnExit(GameState::Playing),
    ));
    if drop {
        let path = flow.centerline();
        let size = if flow.waterfall { 0.018 } else { 0.012 };
        commands.spawn((
            Name::new("E203 Gefälle-Wassertropfen"),
            GlacierVisual {
                motion: Motion::Drop { path, size },
                contact: *contact,
                age: 0.,
                life: life * 0.86,
            },
            Mesh3d(art.bead.clone()),
            MeshMaterial3d(art.bead_material.clone()),
            AbsolutePosition(at),
            Transform::from_translation(render_translation(at, origin)).with_scale(Vec3::ZERO),
            NotShadowCaster,
            Pickable::IGNORE,
            DespawnOnExit(GameState::Playing),
        ));
    }
}
fn spawn(
    mut commands: Commands,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    events: Res<ConfirmedLayerEvents>,
    epoch: Res<SnapshotEpoch>,
    time: Res<Time<Real>>,
    prefs: Option<Res<Preferences>>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, With<MainCamera>>,
    art: Res<Art>,
    mut meshes: ResMut<Assets<Mesh>>,
    existing: Query<(Entity, &GlacierVisual)>,
    mut cursor: ResMut<Cursor>,
    mut claims: ResMut<GlacierClaims>,
) {
    *claims = GlacierClaims {
        seq: events.seq,
        ..default()
    };
    if cursor.epoch != Some(epoch.0) {
        for (e, _) in &existing {
            commands.entity(e).try_despawn();
        }
    } else if prefs
        .as_ref()
        .is_none_or(|p| !p.reduced_motion && p.graphics.particles_count() > 0)
    {
        // If a *new* receipt arrives at the very same ongoing visible
        // contact, don't overlay the old E108 strip or new E110 splinters
        // on this still-live larger effect. Ownership is local, positional
        // and expires with the entity; a new distant contact is independent.
        for (_, fx) in &existing {
            if fx.age >= fx.life {
                continue;
            }
            for c in &events.contacts {
                if c.cause != fx.contact.cause || c.position.distance(fx.contact.position) > 0.18 {
                    continue;
                }
                match &fx.motion {
                    Motion::Fragment { .. } if c.material == fx.contact.material => {
                        claims.fracture.insert((c.cause, c.material));
                    }
                    Motion::Ribbon => {
                        claims.runoff.insert(c.cause);
                    }
                    _ => {}
                }
            }
        }
    }
    let now = time.elapsed_secs_f64();
    if !cursor.accepts(epoch.0, events.seq, now) || prefs.as_ref().is_some_and(|p| p.reduced_motion)
    {
        return;
    }
    let Some(seq) = events.seq else {
        return;
    };
    let Some(v) = ice.volume() else {
        return;
    };
    let Some(eye) = camera.iter().next().map(|t| origin.absolute(t.translation)) else {
        return;
    };
    let (cap, distance) = fx_limits(prefs.as_deref());
    let slots = reserved_slots(cap).saturating_sub(existing.iter().count());
    if slots == 0 {
        return;
    }
    let mut near = events
        .contacts
        .iter()
        .filter(|c| c.position.is_finite() && c.position.distance(eye) < distance.min(RANGE_M))
        .collect::<Vec<_>>();
    near.sort_by(|a, b| {
        a.position
            .distance_squared(eye)
            .total_cmp(&b.position.distance_squared(eye))
            .then(a.cause.cmp(&b.cause))
            .then(a.material.cmp(&b.material))
    });
    // Bound expensive real surface probes even when no candidate qualifies.
    if !near.is_empty() {
        cursor.next_s = now + GROUP_INTERVAL_S;
    }
    for c in near.into_iter().take(MAX_CONTACT_CANDIDATES) {
        let Some(source) = confirmed_source(&grid, v, c) else {
            continue;
        };
        let rim = if claims.owns_fracture(seq, c) {
            None
        } else {
            rim_with(source, grid.radius(), |d| column(&grid, v, d))
        };
        let flow = if claims.owns_runoff(seq, c.cause) {
            None
        } else {
            flow_with(source, grid.radius(), |d| column(&grid, v, d))
        };
        if rim.is_none() && flow.is_none() {
            continue;
        }
        let mut remaining = slots;
        // When both qualify, reserve one slot for real water; remaining
        // cosmetic chips replace the ordinary E110 material fragment layer.
        if let Some(rim) = rim {
            let n = (remaining.saturating_sub(if flow.is_some() { 1 } else { 0 })).min(3);
            for i in 0..n {
                emit_fragment(&mut commands, &art, origin.0, rim, c, seq, i);
            }
            if n > 0 {
                claims.fracture.insert((c.cause, c.material));
                remaining -= n;
            }
        }
        if let Some(flow) = flow
            && remaining > 0
        {
            emit_flow(
                &mut commands,
                &art,
                &mut meshes,
                origin.0,
                &flow,
                c,
                remaining > 1,
            );
            claims.runoff.insert(c.cause);
        }
        if !claims.fracture.is_empty() || !claims.runoff.is_empty() {
            cursor.next_s = now + GROUP_INTERVAL_S;
            break;
        }
    }
}
fn path_position(path: &[DVec3], fraction: f64) -> DVec3 {
    let total: f64 = path.windows(2).map(|p| p[0].distance(p[1])).sum();
    let mut left = total * fraction.clamp(0., 1.);
    for segment in path.windows(2) {
        let length = segment[0].distance(segment[1]);
        if left <= length {
            return segment[0].lerp(segment[1], (left / length.max(1e-9)).clamp(0., 1.));
        }
        left -= length;
    }
    path[path.len() - 1]
}
fn animate(
    mut commands: Commands,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    art: Res<Art>,
    time: Res<Time>,
    prefs: Option<Res<Preferences>>,
    origin: Res<WorldOrigin>,
    camera: Query<&Transform, (With<MainCamera>, Without<GlacierVisual>)>,
    mut effects: Query<(
        Entity,
        &mut GlacierVisual,
        &mut AbsolutePosition,
        &mut Transform,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
) {
    let dt = time.delta_secs();
    let visual_enabled = prefs.as_ref().is_none_or(|p| !p.reduced_motion);
    let (cap, distance) = fx_limits(prefs.as_deref());
    let cap = reserved_slots(cap);
    let mut retained = 0usize;
    let eye = camera.iter().next().map(|t| origin.absolute(t.translation));
    for (entity, mut fx, mut pos, mut tr, mut material) in &mut effects {
        fx.age += dt;
        if !visual_enabled
            || retained >= cap
            || ice.volume().is_none()
            || fx.age >= fx.life
            || eye.is_some_and(|eye| eye.distance(pos.0) > distance.min(RANGE_M) * 1.1)
        {
            commands.entity(entity).try_despawn();
            continue;
        }
        retained += 1;
        let progress = (fx.age / fx.life).clamp(0., 1.);
        let t = f64::from(fx.age);
        match &fx.motion {
            Motion::Fragment {
                start,
                velocity,
                up,
                size,
            } => {
                let scale = *size * (1. - progress).sqrt();
                let next = *start + *velocity * t - *up * (0.5 * 2.8 * t * t);
                let dir = next.normalize_or(*up);
                let support = ice.volume().and_then(|v| v.outer_radius(&grid, dir));
                // No physical collider; simply disappear at visual contact.
                if support.is_none_or(|r| next.length() <= r + f64::from(scale * 0.83)) {
                    commands.entity(entity).try_despawn();
                    continue;
                }
                pos.0 = next;
                tr.scale = Vec3::splat(scale);
                tr.rotate_local_z(dt * 4.1);
            }
            Motion::Ribbon => {
                let handle = &art.water[pulse_bin(progress)];
                if &material.0 != handle {
                    material.0 = handle.clone();
                }
            }
            Motion::Drop { path, size } => {
                let fraction = f64::from(progress);
                let next = path_position(path, fraction * fraction * (3. - 2. * fraction));
                pos.0 = next + next.normalize_or(DVec3::Y) * f64::from(*size);
                tr.scale = Vec3::splat(*size * (1. - progress).sqrt() * (progress * 8.).min(1.));
            }
        }
    }
}
pub struct GlacierFxPlugin;
impl Plugin for GlacierFxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<GlacierClaims>()
            .init_resource::<Cursor>()
            .configure_sets(FixedUpdate, GlacierFxSet.in_set(LayerSet::Feedback))
            .add_systems(Startup, setup)
            .add_systems(
                FixedUpdate,
                spawn
                    .in_set(GlacierFxSet)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(Update, animate.run_if(in_state(GameState::Playing)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, strata::WorldSeed},
        game::home_base::HomeBase,
        planet::{
            depth_store::DepthCell,
            patch::{PatchKey, fixture_cell_area, fixture_cell_center},
        },
        session::types::PlayerId,
    };
    use bevy::math::DVec2;

    fn point(dir: DVec3, bed: f64, remaining: f64, removed: f64, wet: Option<f64>) -> Column {
        Column {
            dir,
            surface: VolumeSurfaceSample {
                ground_radius_m: bed,
                outer_radius_m: bed + remaining,
                remaining_m: remaining,
                removed_m: removed,
                material: (remaining > 0.).then_some(MaterialId::Glacier),
                normal: dir,
            },
            water: wet,
        }
    }
    fn downhill(dir: DVec3) -> Option<Column> {
        Some(point(dir, 100. - dir.x * 100. * 0.18, 0., 1., None))
    }
    #[test]
    fn e203_dry_runoff_geometry_only_downhill_and_bounded_at_actual_rails() {
        let source = downhill(DVec3::Y).unwrap();
        let flow = dry_path_with(source, DVec3::X, 100., downhill).expect("descending clear slope");
        assert!(!flow.waterfall && !flow.reaches_water);
        assert!(
            flow.rows.len() <= 1 + MAX_PATH_STEPS * (PATH_STEP_M / PATH_SAMPLE_M).ceil() as usize
        );
        assert!(
            flow.rows
                .windows(2)
                .all(|p| p[1].center.length() < p[0].center.length())
        );
        assert!(
            flow.rows.iter().all(
                |row| [row.left, row.center, row.right].into_iter().all(|pos| {
                    let c = downhill(pos.normalize()).unwrap();
                    (pos.length() - c.support() - LIFT_M).abs() < 1e-8
                })
            )
        );
        let path = flow.centerline();
        let a = path_position(&path, 0.);
        let b = path_position(&path, 1.);
        assert!(a.length() > b.length());
        for i in 1..100 {
            assert!(path_position(&path, i as f64 / 100.).length() < a.length());
        }
        let (anchor, mesh) = ribbon(&flow);
        assert_eq!(anchor, flow.rows[0].center);
        assert_eq!(mesh.count_vertices(), flow.rows.len() * 3);
    }
    #[test]
    fn e203_basin_dry_edge_and_unreleased_rail_do_not_create_water() {
        let flat = |d| Some(point(d, 100., 0., 1., None));
        assert!(flow_with(flat(DVec3::Y).unwrap(), 100., flat).is_none());
        let basin = |d: DVec3| Some(point(d, 100. + 0.5 * (d.x * 100.).powi(2), 0., 1., None));
        assert!(dry_path_with(basin(DVec3::Y).unwrap(), DVec3::X, 100., basin).is_none());
        let blocked = |d: DVec3| {
            let mut c = downhill(d).unwrap();
            // Very thin unreleased ice on the right rail, never a path through it.
            if d.x * 100. >= 0.18 && d.z * 100. >= 0.015 {
                c.surface.remaining_m = 0.001;
                c.surface.outer_radius_m += 0.001;
                c.surface.material = Some(MaterialId::Ice);
            }
            Some(c)
        };
        let path = dry_path_with(blocked(DVec3::Y).unwrap(), DVec3::X, 100., blocked).unwrap();
        assert!(path.rows.last().unwrap().center.normalize().x * 100. < 0.18);
        assert!(!path.reaches_water);
    }
    fn waterfall_column(d: DVec3) -> Option<Column> {
        let x = d.x * 100.;
        Some(if x < 0.035 {
            point(d, 100., 0.35, 0.3, None)
        } else if x < 0.14 {
            point(d, 99.84, 0., 1., None)
        } else {
            point(d, 99.75, 0., 1., Some(100.))
        })
    }
    #[test]
    fn e203_waterfall_only_into_real_water_and_never_through_ice_ridge() {
        let source = waterfall_column(DVec3::Y).unwrap();
        let flow = fall_with(source, DVec3::X, 100., waterfall_column)
            .expect("real open drop to a wet end");
        assert!(flow.waterfall && flow.reaches_water);
        assert!((flow.rows.last().unwrap().center.length() - 100. - LIFT_M).abs() < 1e-8);
        assert!(
            flow.rows
                .windows(2)
                .all(|p| p[1].center.length() < p[0].center.length())
        );
        assert!(flow.rows.iter().all(|row| {
            [row.left, row.center, row.right].into_iter().all(|pos| {
                pos.length()
                    >= waterfall_column(pos.normalize()).unwrap().support() + LIFT_M - 0.001
            })
        }));
        let barrier = |d: DVec3| {
            let x = d.x * 100.;
            if (0.055..0.095).contains(&x) {
                Some(point(d, 100., 0.65, 0., None))
            } else {
                waterfall_column(d)
            }
        };
        assert!(fall_with(source, DVec3::X, 100., barrier).is_none());
        let no_lake = |d: DVec3| {
            let mut p = waterfall_column(d).unwrap();
            p.water = None;
            Some(p)
        };
        assert!(fall_with(source, DVec3::X, 100., no_lake).is_none());
    }
    #[test]
    fn e203_near_budget_and_claims_preserve_existing_pool_and_dedup() {
        for cap in [0, 1, 6, 32, 96, 160] {
            let own = reserved_slots(cap);
            assert!(own <= MAX_EFFECTS && own <= cap / 3);
            assert!((cap - cap / 3) + ((cap / 3) - own) + own <= cap);
        }
        let mut cursor = Cursor::default();
        assert!(!cursor.accepts(1, Some(12), 0.));
        assert!(cursor.accepts(1, Some(13), 0.1));
        assert!(!cursor.accepts(1, Some(13), 0.2));
        assert!(!cursor.accepts(1, Some(12), 0.3));
        cursor.next_s = 0.9;
        assert!(!cursor.accepts(1, Some(14), 0.4));
        assert!(!cursor.accepts(1, Some(14), 1.0));
        assert!(cursor.accepts(1, Some(15), 1.0));
        assert!(!cursor.accepts(2, Some(99), 1.1));
        let cause = Cause::Player(PlayerId::HOST);
        let c = LayerContact {
            cause,
            material: MaterialId::Glacier,
            position: DVec3::Y,
            direct_m3: 0.01,
            patch_m3: 0.01,
        };
        let mut claims = GlacierClaims {
            seq: Some(10),
            ..default()
        };
        assert!(!claims.owns_fracture(10, &c) && !claims.owns_runoff(10, cause));
        claims.fracture.insert((cause, c.material));
        claims.runoff.insert(cause);
        assert!(claims.owns_fracture(10, &c) && claims.owns_runoff(10, cause));
        assert!(!claims.owns_fracture(11, &c) && !claims.owns_runoff(11, cause));
    }
    fn real_fixture() -> (PlanetGrid, VolumeRound) {
        let (b, Some(strata)) = Balancing::load_bundle(crate::balancing::PATH).unwrap() else {
            panic!("production volume profile")
        };
        let profile = strata.freeze(WorldSeed(42), &b.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &b.homebase);
        let v = VolumeRound::new(profile, &grid, &home).unwrap();
        (grid, v)
    }
    /// Existing depth-store fixture pattern: exact real generated support,
    /// a controlled local raster edit, no simulation/weapon execution and no
    /// manufactured ledger receipt. The E110 actual receipt tests remain the
    /// producer proof; these assert the read-only geometry consumer itself.
    #[test]
    fn e203_real_seed42_rim_and_direct_contact_do_not_mutate_any_depth_or_accounting() {
        let (grid, mut v) = real_fixture();
        let sea = v.profile.radius_m + v.profile.strata.relief.kueste_hoehe_m;
        let (hex, center) = grid
            .ids()
            .filter_map(|hex| {
                let center = grid.from_local(hex, fixture_cell_center(32, 32));
                if grid.hex_at(center) != hex {
                    return None;
                }
                let sample = column(&grid, &v, center)?;
                (sample.surface.ground_radius_m > sea + 0.25 && sample.surface.remaining_m > 2.0)
                    .then_some((hex, center))
            })
            .next()
            .expect("actual dry thick ice patch");
        let key = PatchKey { hex, x: 0, y: 0 };
        let baseline = v.strata.baseline(&grid, &v.relief);
        // Expose an actual non-snow upper layer in a small adjacent annulus.
        let mut annulus = [0u64; 64];
        for row in &mut annulus[28..37] {
            *row = ((1u64 << 9) - 1) << 28;
        }
        v.excavation
            .depth_mut()
            .edit_mask(key, &annulus, &baseline, |col, prior, _| {
                let mut total = 0;
                let mut solid = 0;
                for layer in col.layers() {
                    total += layer.depth_mm;
                    if MaterialId::try_from(layer.material)
                        .ok()
                        .is_some_and(|m| m != MaterialId::Snow)
                    {
                        solid = total;
                    }
                }
                if solid == 0 || solid == total {
                    prior
                } else {
                    DepthCell {
                        removed_mm: total - solid,
                        residual_heat_uj: 0,
                    }
                }
            })
            .unwrap();
        let mut cut = [0u64; 64];
        for row in &mut cut[31..34] {
            *row = 0b111u64 << 31;
        }
        let changed = v
            .excavation
            .depth_mut()
            .edit_mask(key, &cut, &baseline, |_, _, _| DepthCell::FINISHED)
            .unwrap();
        drop(baseline);
        assert!(changed.changed_cells > 0);
        let amounts = changed.removed_mm_cells();
        let material = MaterialId::ALL
            .into_iter()
            .max_by_key(|m| amounts[m.index()])
            .unwrap();
        let actual_m3 = amounts[material.index()] as f64 * fixture_cell_area(&grid, hex) / 1000.;
        assert!(actual_m3 >= MIN_DIRECT_M3);
        let (x, y) = changed.representative_removed[material.index()].unwrap();
        let dir = grid.from_local(hex, fixture_cell_center(i32::from(x), i32::from(y)));
        let sample = v.sample(&grid, dir).unwrap();
        let contact = LayerContact {
            cause: Cause::Player(PlayerId::HOST),
            material,
            position: dir * sample.outer_radius_m,
            direct_m3: actual_m3,
            patch_m3: actual_m3,
        };
        let before = v.excavation.depth().snapshot_patch(key);
        let volume = v.removed_m3();
        let receipt = v.accounting.last_seq();
        let source =
            confirmed_source(&grid, &v, &contact).expect("same real changed cell position");
        let rim = rim_with(source, grid.radius(), |d| column(&grid, &v, d))
            .expect("actual deep edited adjacent ice lip");
        assert!(rim.rise_m >= MIN_RIM_RISE_M && rim.at.length() > source.surface.outer_radius_m);
        // Unedited adjacent natural area must never create a new fragment
        // merely from a large original terrain step.
        let invalid = LayerContact {
            position: center * (v.outer_radius(&grid, center).unwrap() + 0.5),
            ..contact
        };
        assert!(confirmed_source(&grid, &v, &invalid).is_none());
        assert_eq!(v.excavation.depth().snapshot_patch(key), before);
        assert_eq!(v.removed_m3(), volume);
        assert_eq!(v.accounting.last_seq(), receipt);
    }
    #[test]
    fn e203_real_seed42_exposed_slope_path_and_near_far_queries_are_readonly() {
        let (grid, mut v) = real_fixture();
        let sea = v.profile.radius_m + v.profile.strata.relief.kueste_hoehe_m;
        let (hex, dir, heading) = grid
            .ids()
            .filter_map(|hex| {
                let dir = grid.from_local(hex, DVec2::splat(0.8));
                if grid.hex_at(dir) != hex {
                    return None;
                }
                let start = column(&grid, &v, dir)?;
                if start.surface.ground_radius_m < sea + 0.4 || start.surface.remaining_m <= 0. {
                    return None;
                }
                for h in directions(dir) {
                    // The exact generated slope must be monotonically descending
                    // over the first 0.10m with a measurable real difference.
                    let mut prev = start.surface.ground_radius_m;
                    let mut okay = true;
                    for i in 1..=12 {
                        let d = offset(dir, h, 0.1 * i as f64 / 12., grid.radius());
                        let bed = v.relief.ground_radius(d)?;
                        if bed > prev + MAX_BACK_RISE_M {
                            okay = false;
                            break;
                        }
                        prev = bed;
                    }
                    if okay && start.surface.ground_radius_m - prev > MIN_DOWN_M * 2. {
                        return Some((hex, dir, h));
                    }
                }
                None
            })
            .next()
            .expect("generated dry slope");
        let key = PatchKey { hex, x: 0, y: 0 };
        let baseline = v.strata.baseline(&grid, &v.relief);
        v.excavation
            .depth_mut()
            .edit_mask(key, &[u64::MAX; 64], &baseline, |_, _, _| {
                DepthCell::FINISHED
            })
            .unwrap();
        drop(baseline);
        let source = column(&grid, &v, dir).unwrap();
        assert!(source.dry() && source.surface.removed_m > 0.);
        let bytes = v.excavation.depth().snapshot_patch(key);
        let before = v.removed_m3();
        let receipt = v.accounting.last_seq();
        let flow = dry_path_with(source, heading, grid.radius(), |d| column(&grid, &v, d))
            .expect("actual fully released graded support");
        for row in &flow.rows {
            for p in [row.left, row.center, row.right] {
                let c = column(&grid, &v, p.normalize()).unwrap();
                assert!(c.dry() || c.water.is_some());
                assert!((p.length() - c.support() - LIFT_M).abs() < 1e-6);
            }
        }
        // Visual distance/graphics changes cannot modify the volume and a
        // second consumer query returns the same actual endpoint.
        let again =
            dry_path_with(source, heading, grid.radius(), |d| column(&grid, &v, d)).unwrap();
        assert_eq!(
            again.rows.last().unwrap().center,
            flow.rows.last().unwrap().center
        );
        assert_eq!(v.excavation.depth().snapshot_patch(key), bytes);
        assert_eq!(v.removed_m3(), before);
        assert_eq!(v.accounting.last_seq(), receipt);
    }
}
