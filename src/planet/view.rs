//! Sichtbare Planetenoberfläche.
//!
//! Jedes Feld hat ein grobes Mesh aus der echten Kugelfläche; nahe der Kamera
//! ersetzt es ein feines, damit niemand schwebt oder einsinkt. Alle teilen ein
//! Material. Es liest das Eis aus drei GPU-Puffern, in die nur Geändertes
//! geschrieben wird:
//!
//! - `fields`: Kopf (Kacheln je Seitenkante, anvisiertes Feld, Radius als f32, 0), danach je
//!   Feld (Bit 31 = fertig, sonst Seite + 1; Fortschritt als f32).
//! - `pages`: je angetautem Feld eine Seite. Pro Kachel ein Eintrag (Bit 0–19
//!   Platz + 1, Bit 20–27 freier Anteil, Bit 31 außerhalb), danach je 4×4
//!   Kacheln der mittlere Anteil als f32, negativ = außerhalb.
//! - `cells`: Plätze für Mischkacheln naher Felder: 64×64 Bits, danach 8×8
//!   Anteile zu je 8 Bit.

use super::{grid::PlanetGrid, ice::IceWorld, overlay::AimedHex, patch::*};
use crate::{
    palette,
    session::{GameState, types::HexId},
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    math::{DVec2, DVec3},
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::{
        ExtractSchedule, MainWorld, Render, RenderApp, RenderSystems,
        render_asset::RenderAssets,
        render_resource::AsBindGroup,
        renderer::RenderQueue,
        storage::{GpuShaderBuffer, ShaderBuffer},
    },
    shader::ShaderRef,
    window::PrimaryWindow,
};
use std::collections::{BTreeSet, HashMap, VecDeque};

const SHADER: &str = "shaders/planet_surface.wesl";

/// Größte Höhenabweichung der Dreiecke von der Kugel, nah und fern.
const NEAR_ERROR_M: f64 = 0.002;
const FAR_ERROR_M: f64 = 0.06;
/// Abstand Kamera–Feldzentrum für feine Meshes, an und aus.
const NEAR_MESH_M: [f64; 2] = [350.0, 420.0];
/// Abstand Kamera–Feldzentrum für einzelne Zellen, an und aus.
const DETAIL_M: [f64; 2] = [300.0, 380.0];
/// So viele Bilder hat das versteckte neue Mesh Zeit für den GPU-Upload.
/// Beim Umschalten steht nie eine zweite sichtbare Bodenschale darüber.
const PREPARE_FRAMES: u8 = 3;
/// Schürze am Feldrand gegen Haarrisse zwischen Meshes.
const SKIRT_M: f64 = 0.1;

const MESHES_PER_FRAME: usize = 2;
const PAGES_PER_FRAME: usize = 2;
const PATCHES_PER_FRAME: usize = 1500;

const MAX_PAGES: usize = 256;
const MAX_PAGE_BYTES: usize = 24 << 20;
const SLOTS: u32 = 65_536;
const SLOT_WORDS: usize = 144;
/// Freie Plätze, ab denen ein weiteres Feld Einzelzellen bekommt. Ein ganzes
/// Feld hat höchstens rund 8.000 Kacheln.
const SLOTS_FOR_FIELD: usize = 8_192;
/// Darunter gibt das entfernteste Feld seine Plätze ab.
const SLOTS_LOW: usize = 512;

const SLOT_MASK: u32 = 0xF_FFFF;
const OUTSIDE: u32 = 1 << 31;
const COMPLETE: u32 = 1 << 31;
const FIELD_HEADER: usize = 4;

type SurfaceMaterial = ExtendedMaterial<StandardMaterial, IceExtension>;

/// Bindet die Eispuffer an das Standardmaterial.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct IceExtension {
    #[storage(100, read_only, visibility(fragment))]
    fields: Handle<ShaderBuffer>,
    #[storage(101, read_only, visibility(fragment))]
    pages: Handle<ShaderBuffer>,
    #[storage(102, read_only, visibility(fragment))]
    cells: Handle<ShaderBuffer>,
}

impl MaterialExtension for IceExtension {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

pub struct PlanetViewPlugin;

impl Plugin for PlanetViewPlugin {
    fn build(&self, app: &mut App) {
        // Opt-in für reproduzierbare Playtests, ohne Logspam im normalen Spiel.
        if std::env::var("EISPLANET_PERF").is_ok_and(|v| v == "1") {
            use bevy::diagnostic::{FrameTimeDiagnosticsPlugin, LogDiagnosticsPlugin};
            if !app.is_plugin_added::<FrameTimeDiagnosticsPlugin>() {
                app.add_plugins(FrameTimeDiagnosticsPlugin::default());
            }
            if !app.is_plugin_added::<LogDiagnosticsPlugin>() {
                app.add_plugins(LogDiagnosticsPlugin::filtered(
                    [
                        FrameTimeDiagnosticsPlugin::FRAME_TIME,
                        FrameTimeDiagnosticsPlugin::FPS,
                        FrameTimeDiagnosticsPlugin::FRAME_COUNT,
                    ]
                    .into_iter()
                    .collect(),
                ));
            }
        }
        app.add_plugins((
            MaterialPlugin::<SurfaceMaterial>::default(),
            super::volume_view::VolumeViewPlugin,
        ))
        .init_resource::<Uploads>()
        .add_systems(
            Update,
            menu_preview_surface.run_if(in_state(GameState::Menu)),
        )
        .add_systems(
            Update,
            (rebuild, update_ice, update_meshes)
                .chain()
                .after(super::overlay::aim)
                .run_if(in_state(GameState::Playing))
                .run_if(legacy_round),
        )
        .add_systems(Update, update_title.run_if(in_state(GameState::Playing)))
        .add_systems(
            Update,
            remove_legacy_volume_view
                .run_if(in_state(GameState::Playing))
                .run_if(volume_round),
        );
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app
                .init_resource::<Uploads>()
                .add_systems(ExtractSchedule, extract_uploads)
                .add_systems(Render, upload.in_set(RenderSystems::PrepareResources));
        }
    }
}

fn legacy_round(ice: Option<Res<IceWorld>>) -> bool {
    ice.is_some_and(|ice| ice.volume().is_none())
}
fn volume_round(ice: Option<Res<IceWorld>>) -> bool {
    ice.is_some_and(|ice| ice.volume().is_some())
}
fn remove_legacy_volume_view(
    mut commands: Commands,
    old: Query<Entity, With<FieldMesh>>,
    surface: Option<Res<Surface>>,
) {
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if surface.is_some() {
        commands.remove_resource::<Surface>();
    }
}
/// E76 uses the actual E70 surface material on a small geometric cap. An
/// immutable zero-state GPU buffer represents *only* visual fresh ice. No
/// IceWorld exists at boot and no game field or progress is touched here.
#[derive(Component)]
struct MenuIcePreview;
fn menu_preview_surface(
    mut commands: Commands,
    grid: Option<Res<PlanetGrid>>,
    values: Res<crate::balancing::Balancing>,
    existing: Query<Entity, With<MenuIcePreview>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<SurfaceMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
) {
    let Some(grid) = grid else {
        return;
    };
    if !existing.is_empty() {
        return;
    }
    let base = crate::models::home_base::preview_base(&grid, &values.homebase);
    let (eye, _, _) = crate::models::home_base::menu_view(&base);
    let radius = grid.radius();
    let horizon = (eye.length_squared() - radius * radius).max(0.).sqrt();
    // Include whole neighbouring hexes beyond the visible horizon and derive
    // exactly the real near-mesh resolution. Same shader, UV, seams and normals.
    let mut state = vec![0u32; FIELD_HEADER + 2 * grid.len()];
    state[0] = 4;
    state[1] = u32::MAX;
    state[2] = (radius as f32).to_bits();
    let material = materials.add(SurfaceMaterial {
        base: StandardMaterial {
            base_color: palette::ICE,
            reflectance: 0.35,
            ..default()
        },
        extension: IceExtension {
            fields: buffers.add(ShaderBuffer::new(state, RenderAssetUsages::default())),
            pages: buffers.add(ShaderBuffer::new(
                vec![0u32; 4],
                RenderAssetUsages::default(),
            )),
            cells: buffers.add(ShaderBuffer::new(
                vec![0u32; 4],
                RenderAssetUsages::default(),
            )),
        },
    });
    let eye_dir = eye.normalize_or(base.anchor);
    for hex in grid.ids() {
        let center = grid.center(hex);
        let side = grid
            .corners(hex)
            .iter()
            .map(|p| p.distance(center) * radius)
            .fold(0., f64::max);
        if center.angle_between(eye_dir) * radius > horizon + side + 20. {
            continue;
        }
        let error = if center.angle_between(eye_dir) * radius < 70. {
            NEAR_ERROR_M
        } else {
            FAR_ERROR_M
        };
        let steps = ((side / (6. * radius * error).sqrt()).ceil() as usize).clamp(2, 64);
        commands.spawn((
            Name::new("Menü / echtes Eisfeld"),
            MenuIcePreview,
            Mesh3d(meshes.add(field_mesh(&grid, hex, steps))),
            MeshMaterial3d(material.clone()),
            AbsolutePosition(center * radius),
            NotShadowCaster,
            DespawnOnExit(GameState::Menu),
        ));
    }
}

/// Die gemeinsame Runde (oder der geladene Spielstand) bestimmt den Titel,
/// nicht die lokalen TOML-Startwerte eines Gasts.
fn update_title(grid: Res<PlanetGrid>, mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    if grid.is_changed() {
        if let Ok(mut window) = windows.single_mut() {
            window.title = format!(
                "Eisplanet – Radius {:.0} m · {} Felder",
                grid.radius(),
                grid.len()
            );
        }
    }
}

/// Teilstück eines Puffers. `offset` in u32-Worten.
struct Write {
    buffer: AssetId<ShaderBuffer>,
    offset: usize,
    data: Vec<u32>,
}

/// Ausstehende Schreibvorgänge, in Reihenfolge.
#[derive(Resource, Default)]
struct Uploads {
    /// Puffer der laufenden Runde; Schreibvorgänge für ältere verfallen.
    live: Vec<AssetId<ShaderBuffer>>,
    writes: Vec<Write>,
}

fn extract_uploads(mut main: ResMut<MainWorld>, mut uploads: ResMut<Uploads>) {
    let Some(mut source) = main.get_resource_mut::<Uploads>() else {
        return;
    };
    let source = source.bypass_change_detection();
    if source.writes.is_empty() {
        return;
    }
    uploads.live.clone_from(&source.live);
    uploads.writes.append(&mut source.writes);
}

fn upload(
    mut uploads: ResMut<Uploads>,
    buffers: Res<RenderAssets<GpuShaderBuffer>>,
    queue: Res<RenderQueue>,
) {
    if uploads.writes.is_empty() {
        return;
    }
    let Uploads { live, writes } = &mut *uploads;
    writes.retain(|write| {
        if !live.contains(&write.buffer) {
            return false;
        }
        // Neue Puffer brauchen einen Moment; bis dahin aufheben.
        let Some(gpu) = buffers.get(write.buffer) else {
            return true;
        };
        let bytes: Vec<u8> = write.data.iter().flat_map(|w| w.to_le_bytes()).collect();
        queue.write_buffer(&gpu.buffer, 4 * write.offset as u64, &bytes);
        false
    });
}

/// Mesh eines Feldes.
#[derive(Component)]
struct FieldMesh;

/// Eine belegte Seite: Kachelübersicht eines angetauten, offenen Feldes.
struct Page {
    hex: HexId,
    /// Mischkacheln zeigen Einzelzellen
    detail: bool,
    entries: Vec<u32>,
    /// Anteil jeder Kachel innerhalb des Feldes, 255 = ganz, 0 = außerhalb
    cover: Vec<u8>,
}

struct NearMesh {
    entity: Entity,
    frames: u8,
}

/// Lokaler Zustand der Darstellung einer Runde.
#[derive(Resource)]
struct Surface {
    material: Handle<SurfaceMaterial>,
    fields: AssetId<ShaderBuffer>,
    pages_buffer: AssetId<ShaderBuffer>,
    cells: AssetId<ShaderBuffer>,
    /// Kacheln je Seitenkante, durch 4 teilbar
    size: usize,
    pages: Vec<Option<Page>>,
    page_of: Vec<Option<usize>>,
    free_slots: Vec<u32>,
    /// Angetaute Felder ohne Seite
    waiting: BTreeSet<HexId>,
    queue: VecDeque<PatchKey>,
    far: Vec<Entity>,
    near: HashMap<HexId, NearMesh>,
    near_steps: usize,
    aimed: Option<HexId>,
    writes: Vec<Write>,
}

impl Surface {
    fn page_words(&self) -> usize {
        page_words(self.size)
    }

    fn write(&mut self, buffer: AssetId<ShaderBuffer>, offset: usize, data: Vec<u32>) {
        self.writes.push(Write {
            buffer,
            offset,
            data,
        });
    }

    fn write_field(&mut self, ice: &IceWorld, hex: HexId) {
        let index = hex.0 as usize;
        let state = if ice.is_complete(hex) {
            COMPLETE
        } else {
            self.page_of[index].map_or(0, |page| page as u32 + 1)
        };
        let progress = ice.progress(hex) as f32;
        self.write(
            self.fields,
            FIELD_HEADER + 2 * index,
            vec![state, progress.to_bits()],
        );
    }

    /// Schreibt die ganze Seite samt gröberer Stufe.
    fn write_page(&mut self, index: usize) {
        let Some(page) = &self.pages[index] else {
            return;
        };
        let groups = self.size / 4;
        let mut data = page.entries.clone();
        data.extend(
            (0..groups * groups)
                .map(|g| group_mean(page, self.size, g % groups, g / groups).to_bits()),
        );
        self.write(self.pages_buffer, index * self.page_words(), data);
    }

    fn load_page(&mut self, grid: &PlanetGrid, ice: &IceWorld, index: usize, hex: HexId) {
        let cover = field_cover(grid, hex, self.size);
        let mut entries: Vec<u32> = cover
            .iter()
            .map(|&c| if c == 0 { OUTSIDE } else { 0 })
            .collect();
        for key in ice.touched_patches(hex) {
            if let Some(i) = patch_index(self.size, key)
                && cover[i] > 0
            {
                entries[i] = fraction(&ice.patch(key), cover[i]) << 20;
            }
        }
        self.pages[index] = Some(Page {
            hex,
            detail: false,
            entries,
            cover,
        });
        self.page_of[hex.0 as usize] = Some(index);
        self.write_page(index);
        self.write_field(ice, hex);
    }

    /// Gibt alle Zellenplätze einer Seite frei. Die Übersicht bleibt.
    fn drop_detail(&mut self, index: usize) {
        let Some(page) = &mut self.pages[index] else {
            return;
        };
        page.detail = false;
        for entry in &mut page.entries {
            if *entry & SLOT_MASK != 0 {
                self.free_slots.push((*entry & SLOT_MASK) - 1);
                *entry &= !SLOT_MASK;
            }
        }
    }

    fn drop_page(&mut self, index: usize) -> Option<HexId> {
        self.drop_detail(index);
        let page = self.pages[index].take()?;
        self.page_of[page.hex.0 as usize] = None;
        Some(page.hex)
    }

    /// Überträgt den aktuellen Stand einer Kachel. `false`, wenn nichts zu tun war.
    fn refresh_patch(&mut self, ice: &IceWorld, key: PatchKey) -> bool {
        let (Some(index), Some(i)) = (
            self.page_of[key.hex.0 as usize],
            patch_index(self.size, key),
        ) else {
            return false;
        };
        let Some(page) = &mut self.pages[index] else {
            return false;
        };
        if page.cover[i] == 0 {
            return false;
        }
        let view = ice.patch(key);
        let mut slot = page.entries[i] & SLOT_MASK;
        let mut cells = None;
        match &view {
            PatchView::Mixed(bits) if page.detail => {
                if slot == 0 {
                    slot = self.free_slots.pop().map_or(0, |free| free + 1);
                }
                if slot != 0 {
                    cells = Some(slot_data(bits));
                }
            }
            _ if slot != 0 => {
                self.free_slots.push(slot - 1);
                slot = 0;
            }
            _ => {}
        }
        let entry = slot | fraction(&view, page.cover[i]) << 20;
        let changed = entry != page.entries[i];
        page.entries[i] = entry;
        let (gx, gy) = (i % self.size / 4, i / self.size / 4);
        let mean = group_mean(page, self.size, gx, gy);

        if let Some(data) = cells {
            self.write(self.cells, (slot as usize - 1) * SLOT_WORDS, data);
        }
        if changed {
            let start = index * self.page_words();
            let group = self.size * self.size + gy * (self.size / 4) + gx;
            self.write(self.pages_buffer, start + i, vec![entry]);
            self.write(self.pages_buffer, start + group, vec![mean.to_bits()]);
        }
        true
    }

    /// Entfernteste Seite, wahlweise nur solche mit Einzelzellen.
    fn farthest(&self, grid: &PlanetGrid, eye: DVec3, detail_only: bool) -> Option<(usize, f64)> {
        self.pages
            .iter()
            .enumerate()
            .filter_map(|(i, page)| Some((i, page.as_ref()?)))
            .filter(|(_, page)| page.detail || !detail_only)
            .map(|(i, page)| (i, distance(grid, eye, page.hex)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }
}

fn page_words(size: usize) -> usize {
    size * size + (size / 4) * (size / 4)
}

fn distance(grid: &PlanetGrid, eye: DVec3, hex: HexId) -> f64 {
    eye.distance(grid.center(hex) * grid.radius())
}

fn patch_index(size: usize, key: PatchKey) -> Option<usize> {
    let half = size as i32 / 2;
    let (x, y) = (key.x as i32 + half, key.y as i32 + half);
    let range = 0..size as i32;
    (range.contains(&x) && range.contains(&y)).then(|| y as usize * size + x as usize)
}

/// Freier Anteil der Kachel innerhalb des Feldes, 0 bis 255. Nur ganz freie
/// oder unberührte Kacheln erreichen die Endwerte.
fn fraction(view: &PatchView, cover: u8) -> u32 {
    match view {
        PatchView::Ice => 0,
        PatchView::Free => 255,
        PatchView::Mixed(bits) => {
            let free: u32 = bits.iter().map(|row| row.count_ones()).sum();
            let inside = (PATCH_CELLS * PATCH_CELLS) as f32 * cover as f32 / 255.0;
            match free {
                0 => 0,
                _ => ((free as f32 / inside * 255.0) as u32).clamp(1, 254),
            }
        }
    }
}

/// Bits zeilenweise als (niedrig, hoch), danach 8×8 Anteile zu je 8 Bit.
fn slot_data(bits: &PatchBits) -> Vec<u32> {
    let mut data = Vec::with_capacity(SLOT_WORDS);
    for row in bits {
        data.push(*row as u32);
        data.push((*row >> 32) as u32);
    }
    for rows in bits.chunks_exact(8) {
        let mut counts = [0u32; 8];
        for row in rows {
            for (x, count) in counts.iter_mut().enumerate() {
                *count += (row >> (8 * x) & 0xFF).count_ones();
            }
        }
        for four in counts.chunks_exact(4) {
            data.push(
                (0..4)
                    .map(|i| (four[i] * 255 / 64) << (8 * i))
                    .fold(0, |a, b| a | b),
            );
        }
    }
    data
}

/// Mittlerer freier Anteil von 4×4 Kacheln, -1 außerhalb des Feldes.
fn group_mean(page: &Page, size: usize, gx: usize, gy: usize) -> f32 {
    let (mut free, mut area) = (0, 0);
    for y in 4 * gy..4 * gy + 4 {
        for x in 4 * gx..4 * gx + 4 {
            let i = y * size + x;
            let cover = page.cover[i] as u32;
            free += (page.entries[i] >> 20 & 0xFF) * cover;
            area += cover;
        }
    }
    if area == 0 {
        -1.0
    } else {
        free as f32 / (area as f32 * 255.0)
    }
}

/// Anteil jeder Kachel innerhalb des Feldes. Die Ränder sind Großkreise und
/// weichen in der Projektion nur um Zentimeter von Geraden ab.
fn field_cover(grid: &PlanetGrid, hex: HexId, size: usize) -> Vec<u8> {
    let corners: Vec<DVec2> = grid
        .corners(hex)
        .iter()
        .map(|&corner| grid.to_local(hex, corner))
        .collect();
    // Kanten als (Punkt, Normale nach innen)
    let edges: Vec<(DVec2, DVec2)> = (0..corners.len())
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % corners.len()]);
            (a, (b - a).perp().normalize())
        })
        .collect();
    let half = size as f64 / 2.0;
    let reach = PATCH_M * std::f64::consts::FRAC_1_SQRT_2 + 0.1;
    let mut cover = Vec::with_capacity(size * size);
    for y in 0..size {
        for x in 0..size {
            let min = DVec2::new(x as f64 - half, y as f64 - half) * PATCH_M;
            let center = min + PATCH_M / 2.0;
            let inside = edges
                .iter()
                .map(|(a, normal)| (center - *a).dot(*normal))
                .fold(f64::MAX, f64::min);
            cover.push(if inside >= reach {
                255
            } else if inside <= -reach {
                0
            } else {
                let mut shape = vec![
                    min,
                    min + DVec2::X * PATCH_M,
                    min + PATCH_M,
                    min + DVec2::Y * PATCH_M,
                ];
                for &(a, normal) in &edges {
                    shape = clip(&shape, a, normal);
                }
                (polygon_area(&shape) / (PATCH_M * PATCH_M) * 255.0).round() as u8
            });
        }
    }
    cover
}

/// Teil des Vielecks auf der Innenseite einer Geraden.
fn clip(shape: &[DVec2], a: DVec2, normal: DVec2) -> Vec<DVec2> {
    let side = |p: DVec2| (p - a).dot(normal);
    let mut result = Vec::with_capacity(shape.len() + 1);
    for (i, &p) in shape.iter().enumerate() {
        let q = shape[(i + 1) % shape.len()];
        let (d, e) = (side(p), side(q));
        if d >= 0.0 {
            result.push(p);
        }
        if (d >= 0.0) != (e >= 0.0) {
            result.push(p + (q - p) * (d / (d - e)));
        }
    }
    result
}

fn polygon_area(shape: &[DVec2]) -> f64 {
    (0..shape.len())
        .map(|i| shape[i].perp_dot(shape[(i + 1) % shape.len()]))
        .sum::<f64>()
        / 2.0
}

/// Legt Puffer, Material und grobe Meshes zu Rundenbeginn neu an.
fn rebuild(
    mut commands: Commands,
    grid: Res<PlanetGrid>,
    old: Query<Entity, With<FieldMesh>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut materials: ResMut<Assets<SurfaceMaterial>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut uploads: ResMut<Uploads>,
) {
    if !grid.is_changed() && !old.is_empty() {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }

    let radius = grid.radius();
    let (mut reach, mut side) = (0f64, 0f64);
    for hex in grid.ids() {
        for &corner in grid.corners(hex) {
            reach = reach.max(grid.to_local(hex, corner).length());
            side = side.max(corner.distance(grid.center(hex)) * radius);
        }
    }
    let half = (reach / PATCH_M).ceil() as usize + 1;
    let size = 2 * half.next_multiple_of(2);
    let page_bytes = 4 * page_words(size);
    let page_count = (MAX_PAGE_BYTES / page_bytes)
        .clamp(1, MAX_PAGES)
        .min(grid.len());

    let mut buffer = |words: usize| {
        buffers.add(ShaderBuffer::with_size(
            4 * words as u64,
            RenderAssetUsages::default(),
        ))
    };
    let extension = IceExtension {
        fields: buffer(FIELD_HEADER + 2 * grid.len()),
        pages: buffer(page_count * page_words(size)),
        cells: buffer(SLOTS as usize * SLOT_WORDS),
    };
    let (fields, pages_buffer, cells) = (
        extension.fields.id(),
        extension.pages.id(),
        extension.cells.id(),
    );
    let material = materials.add(SurfaceMaterial {
        base: StandardMaterial {
            base_color: palette::ICE,
            reflectance: 0.35,
            ..default()
        },
        extension,
    });

    // Abweichung in Dreiecksmitte: h² / 6r
    let steps = |error: f64| {
        let edge = (6.0 * radius * error).sqrt();
        ((side / edge).ceil() as usize).clamp(2, 64)
    };
    let far_steps = steps(FAR_ERROR_M);
    let far = grid
        .ids()
        .map(|hex| {
            let mesh = meshes.add(field_mesh(&grid, hex, far_steps));
            spawn_field(&mut commands, &grid, hex, mesh, &material)
        })
        .collect();

    uploads.live = vec![fields, pages_buffer, cells];
    uploads.writes = vec![Write {
        buffer: fields,
        offset: 0,
        data: vec![size as u32, u32::MAX, (radius as f32).to_bits(), 0],
    }];
    commands.insert_resource(Surface {
        material,
        fields,
        pages_buffer,
        cells,
        size,
        pages: (0..page_count).map(|_| None).collect(),
        page_of: vec![None; grid.len()],
        free_slots: (0..SLOTS).rev().collect(),
        waiting: grid.ids().collect(),
        queue: VecDeque::new(),
        far,
        near: HashMap::new(),
        near_steps: steps(NEAR_ERROR_M),
        aimed: None,
        writes: Vec::new(),
    });
}

fn spawn_field(
    commands: &mut Commands,
    grid: &PlanetGrid,
    hex: HexId,
    mesh: Handle<Mesh>,
    material: &Handle<SurfaceMaterial>,
) -> Entity {
    commands
        .spawn((
            Name::new(format!("Feld {}", hex.0)),
            FieldMesh,
            Mesh3d(mesh),
            MeshMaterial3d(material.clone()),
            AbsolutePosition(grid.center(hex) * grid.radius()),
            NotShadowCaster,
            DespawnOnExit(GameState::Playing),
        ))
        .id()
}

/// Einziger Abnehmer von `IceWorld::take_dirty`.
fn update_ice(
    grid: Res<PlanetGrid>,
    mut ice: ResMut<IceWorld>,
    aimed: Res<AimedHex>,
    origin: Res<WorldOrigin>,
    camera: Single<&Transform, With<MainCamera>>,
    mut surface: ResMut<Surface>,
    mut uploads: ResMut<Uploads>,
) {
    let eye = origin.absolute(camera.translation);
    let surface = &mut *surface;
    let dirty = ice.bypass_change_detection().take_dirty();
    let ice = &*ice;

    if surface.aimed != aimed.0 {
        surface.aimed = aimed.0;
        let id = aimed.0.map_or(u32::MAX, |hex| hex.0);
        surface.write(surface.fields, 1, vec![id]);
    }

    if dirty.all {
        for index in 0..surface.pages.len() {
            surface.drop_page(index);
        }
        surface.queue.clear();
        surface.waiting = grid.ids().collect();
    }
    // Zu Rundenbeginn und nach `all` stehen alle Felder an: Stand schreiben und
    // nur die angetauten für eine Seite vormerken.
    if surface.waiting.len() == grid.len() {
        // Bei Snapshot/Neustart ein zusammenhängender Transfer. Alle
        // Seitenzuordnungen sind hier leer; Fortschritt kommt aus IceWorld.
        let mut fields = Vec::with_capacity(2 * grid.len());
        for hex in grid.ids() {
            fields.push(if ice.is_complete(hex) { COMPLETE } else { 0 });
            fields.push((ice.progress(hex) as f32).to_bits());
        }
        surface.write(surface.fields, FIELD_HEADER, fields);
        surface
            .waiting
            .retain(|&hex| ice.progress(hex) > 0.0 && !ice.is_complete(hex));
    } else {
        let touched = dirty.patches.iter().map(|key| key.hex);
        let hexes: BTreeSet<HexId> = dirty.hexes.iter().copied().chain(touched).collect();
        for hex in hexes {
            let page = surface.page_of[hex.0 as usize];
            if ice.is_complete(hex) {
                surface.waiting.remove(&hex);
                if let Some(index) = page {
                    surface.drop_page(index);
                }
            } else if page.is_none() {
                surface.waiting.insert(hex);
            }
            surface.write_field(ice, hex);
        }
        for &key in &dirty.patches {
            surface.queue.push_front(key);
        }
    }

    load_waiting(surface, &grid, ice, eye);
    update_detail(surface, &grid, ice, eye);

    let mut budget = PATCHES_PER_FRAME;
    while budget > 0
        && let Some(key) = surface.queue.pop_front()
    {
        if surface.refresh_patch(ice, key) {
            budget -= 1;
        }
    }

    if !surface.writes.is_empty() {
        uploads.writes.append(&mut surface.writes);
    }
}

/// Gibt angetauten Feldern eine Seite, die nächsten zuerst.
fn load_waiting(surface: &mut Surface, grid: &PlanetGrid, ice: &IceWorld, eye: DVec3) {
    for _ in 0..PAGES_PER_FRAME {
        let Some((hex, near)) = surface
            .waiting
            .iter()
            .map(|&hex| (hex, distance(grid, eye, hex)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
        else {
            return;
        };
        let index = match surface.pages.iter().position(Option::is_none) {
            Some(index) => index,
            None => {
                // Alles belegt: nur für deutlich nähere Felder tauschen. Ohne Seite
                // zeigt ein Feld seinen Fortschritt als gleichmäßige Farbe.
                let Some((index, far)) = surface.farthest(grid, eye, false) else {
                    return;
                };
                if far < 1.3 * near {
                    return;
                }
                if let Some(old) = surface.drop_page(index) {
                    surface.write_field(ice, old);
                    surface.waiting.insert(old);
                }
                index
            }
        };
        surface.waiting.remove(&hex);
        surface.load_page(grid, ice, index, hex);
    }
}

/// Schaltet Einzelzellen je Feld nach Abstand an und ab.
fn update_detail(surface: &mut Surface, grid: &PlanetGrid, ice: &IceWorld, eye: DVec3) {
    let mut wanted: Vec<(usize, HexId, f64)> = Vec::new();
    for index in 0..surface.pages.len() {
        let Some(page) = &surface.pages[index] else {
            continue;
        };
        let (hex, detail, far) = (page.hex, page.detail, distance(grid, eye, page.hex));
        if detail && far > DETAIL_M[1] {
            surface.drop_detail(index);
            surface.write_page(index);
        } else if !detail && far < DETAIL_M[0] {
            wanted.push((index, hex, far));
        }
    }
    wanted.sort_by(|a, b| a.2.total_cmp(&b.2));

    // Plätze knapp oder ein nahes Feld wartet: das entfernteste gibt ab.
    let blocked = wanted
        .first()
        .filter(|_| surface.free_slots.len() < SLOTS_FOR_FIELD)
        .map(|&(_, _, far)| 1.3 * far);
    if blocked.is_some() || surface.free_slots.len() < SLOTS_LOW {
        let count = surface.pages.iter().flatten().filter(|p| p.detail).count();
        if let Some((index, far)) = surface.farthest(grid, eye, true)
            && count > 1
            && blocked.is_none_or(|limit| far > limit)
        {
            surface.drop_detail(index);
            surface.write_page(index);
            // Kacheln, die zuletzt leer ausgingen, nachholen.
            let rest: Vec<HexId> = surface
                .pages
                .iter()
                .flatten()
                .filter(|page| page.detail)
                .map(|page| page.hex)
                .collect();
            for hex in rest {
                surface.queue.extend(ice.touched_patches(hex));
            }
        }
    }
    for (index, hex, _) in wanted {
        if surface.free_slots.len() < SLOTS_FOR_FIELD {
            break;
        }
        if let Some(page) = &mut surface.pages[index] {
            page.detail = true;
            surface.queue.extend(ice.touched_patches(hex));
        }
    }
}

/// Opt-in review readiness only: observe the existing fine mesh and actual
/// visibility after its ordinary upload preparation. Never creates, exposes
/// or modifies a mesh. A short render dwell still follows for pipeline and
/// screenshot readiness; final visual inspection remains essential.
pub(crate) fn review_near_surface_ready(world: &World, hex: HexId) -> bool {
    world
        .get_resource::<Surface>()
        .and_then(|surface| surface.near.get(&hex))
        .is_some_and(|near| {
            near.frames >= PREPARE_FRAMES
                && world.get::<Visibility>(near.entity) == Some(&Visibility::Inherited)
                && world.get::<Mesh3d>(near.entity).is_some()
        })
}
/// Tauscht nahe der Kamera grobe gegen feine Meshes.
fn update_meshes(
    mut commands: Commands,
    grid: Res<PlanetGrid>,
    origin: Res<WorldOrigin>,
    camera: Single<&Transform, With<MainCamera>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut surface: ResMut<Surface>,
    mut visibility: Query<&mut Visibility, With<FieldMesh>>,
) {
    let eye = origin.absolute(camera.translation);
    let surface = &mut *surface;
    let far = &surface.far;
    let mut show = |entity: Entity, value: Visibility| {
        if let Ok(mut current) = visibility.get_mut(entity) {
            current.set_if_neq(value);
        }
    };
    surface.near.retain(|&hex, near| {
        if distance(&grid, eye, hex) > NEAR_MESH_M[1] {
            show(far[hex.0 as usize], Visibility::Inherited);
            commands.entity(near.entity).despawn();
            return false;
        }
        if near.frames < PREPARE_FRAMES {
            near.frames += 1;
        } else {
            show(far[hex.0 as usize], Visibility::Hidden);
            show(near.entity, Visibility::Inherited);
        }
        true
    });

    // Die Zentren im Nahbereich bilden eine Kugelkappe. Von jedem Zentrum
    // darin gibt es im Delaunay-Netz einen monoton kürzeren Weg zum Start.
    // So kostet der LOD-Wechsel nur lokale Felder statt des ganzen Planeten.
    let start = grid.hex_at(eye.normalize_or(DVec3::Y));
    let mut visited = BTreeSet::from([start]);
    let mut frontier = vec![start];
    let mut missing = Vec::new();
    while let Some(hex) = frontier.pop() {
        let d = distance(&grid, eye, hex);
        if d >= NEAR_MESH_M[0] {
            continue;
        }
        if !surface.near.contains_key(&hex) {
            missing.push((d, hex));
        }
        for &neighbor in grid.neighbors(hex) {
            if visited.insert(neighbor) {
                frontier.push(neighbor);
            }
        }
    }
    missing.sort_by(|a, b| a.0.total_cmp(&b.0));
    for &(_, hex) in missing.iter().take(MESHES_PER_FRAME) {
        let mesh = meshes.add(field_mesh(&grid, hex, surface.near_steps));
        let entity = spawn_field(&mut commands, &grid, hex, mesh, &surface.material);
        commands.entity(entity).insert(Visibility::Hidden);
        surface.near.insert(hex, NearMesh { entity, frames: 0 });
    }
}

/// Feld als Fächer aus unterteilten Dreiecken auf der Kugel, relativ zum
/// Feldzentrum. Nachbarn teilen bei gleicher Teilung bitgleiche Randpunkte.
fn field_mesh(grid: &PlanetGrid, hex: HexId, steps: usize) -> Mesh {
    let radius = grid.radius();
    let center = grid.center(hex);
    let corners = grid.corners(hex);
    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut normals: Vec<[f32; 3]> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut borders: Vec<[f32; 2]> = Vec::new();
    let mut indices: Vec<u32> = Vec::new();
    let mut vertex = |dir: DVec3, height: f64, border: f64| {
        let index = positions.len() as u32;
        positions.push(((dir * height - center * radius).as_vec3()).to_array());
        normals.push(dir.as_vec3().to_array());
        uvs.push(grid.to_local(hex, dir).as_vec2().to_array());
        borders.push([hex.0 as f32, border as f32]);
        index
    };

    for (i, &a) in corners.iter().enumerate() {
        let b = corners[(i + 1) % corners.len()];
        let inward = a.cross(b).normalize();
        let mut previous: Vec<u32> = Vec::new();
        for j in 0..=steps {
            let mut row = Vec::with_capacity(j + 1);
            for k in 0..=j {
                let dir =
                    (center * (steps - j) as f64 + (a * (j - k) as f64 + b * k as f64)).normalize();
                let border = if j == steps {
                    0.0
                } else {
                    dir.dot(inward) * radius
                };
                row.push(vertex(dir, radius, border));
            }
            for k in 0..j {
                indices.extend([previous[k], row[k], row[k + 1]]);
                if k + 1 < j {
                    indices.extend([previous[k], row[k + 1], previous[k + 1]]);
                }
            }
            previous = row;
        }
        let skirt: Vec<u32> = (0..=steps)
            .map(|k| {
                let dir = (a * (steps - k) as f64 + b * k as f64).normalize();
                let out = (dir - inward * (SKIRT_M / radius)).normalize();
                vertex(out, radius - SKIRT_M, 0.0)
            })
            .collect();
        for k in 0..steps {
            indices.extend([previous[k], skirt[k], skirt[k + 1]]);
            indices.extend([previous[k], skirt[k + 1], previous[k + 1]]);
        }
    }

    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, borders)
    .with_inserted_indices(Indices::U32(indices))
}

#[cfg(test)]
mod perf;
