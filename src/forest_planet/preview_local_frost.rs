//! E247 native preview visual frost. One authoritative world-space texture is
//! shared by every authored frost overlay; the shader tests actual fragments,
//! not roots or material classes. Never changes terrain or collision.
use crate::{
    HALF, Patch, preview_layout::nature_lod::NaturePlant, preview_scene_contact::SceneContactTag,
    preview_vegetation_snow::TreeMelt,
};
use bevy::{
    asset::{AssetId, AssetPath, RenderAssetUsages},
    image::{ImageSampler, ImageSamplerDescriptor},
    material::OpaqueRendererMethod,
    math::Affine3A,
    mesh::{MeshTag, PrimitiveTopology, VertexAttributeValues},
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    render::storage::ShaderBuffer,
    shader::ShaderRef,
    transform::TransformSystems,
    world_serialization::WorldAssetRoot,
};
use std::collections::HashMap;

const MASK_SIDE: usize = 1024;
const SHADER: &str = "forest_preview/local_frost.wesl";
const SPAN: f32 = 2. * HALF;
const STEP: f32 = SPAN / MASK_SIDE as f32;

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
struct LocalFrostExtension {
    #[uniform(100)]
    bounds: Vec4,
    #[texture(101)]
    #[sampler(102)]
    mask: Handle<Image>,
    #[storage(103, read_only)]
    tree_marks: Handle<ShaderBuffer>,
}
impl MaterialExtension for LocalFrostExtension {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    // The thin overlay does not cast the permanent roof's shadow or write
    // stale prepass depth on the unheated side. The original building still
    // uses its own ordinary PBR shadow and depth pipelines.
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}
type LocalFrostMaterial = ExtendedMaterial<StandardMaterial, LocalFrostExtension>;
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
struct LocalTintExtension {
    #[uniform(100)]
    bounds: Vec4,
    #[texture(101)]
    #[sampler(102)]
    mask: Handle<Image>,
    #[storage(103, read_only)]
    tree_marks: Handle<ShaderBuffer>,
}
impl MaterialExtension for LocalTintExtension {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    // The underlying living tree still casts its real foliage shadows. Only
    // colour/roughness change, never silhouette or prepass visibility.
}
type LocalTintMaterial = ExtendedMaterial<StandardMaterial, LocalTintExtension>;

#[derive(Resource)]
struct LocalFrostMask {
    handle: Handle<Image>,
    revision: u64,
    materials: HashMap<AssetId<StandardMaterial>, Handle<LocalFrostMaterial>>,
    tint_materials: HashMap<(AssetId<StandardMaterial>, u8), Handle<LocalTintMaterial>>,
    tree_marks: Handle<ShaderBuffer>,
    tree_slots: HashMap<u64, u32>,
    uploaded: (u64, usize),
}
#[derive(Component)]
struct ClassifiedFrostMesh;
#[derive(Component)]
struct LocalIcicle {
    original_scale: Vec3,
    world_anchor: Vec2,
    shown: f32,
    target: f32,
    revision: u64,
}

pub struct LocalFrostPlugin;
impl Plugin for LocalFrostPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            MaterialPlugin::<LocalFrostMaterial>::default(),
            MaterialPlugin::<LocalTintMaterial>::default(),
        ))
        .add_systems(Startup, setup_mask)
        .add_systems(
            PostUpdate,
            (
                refresh_mask,
                localize_overlay_materials,
                refresh_tree_marks,
                update_normal_snow,
                register_icicles,
                update_icicles,
            )
                .chain()
                .after(TransformSystems::Propagate),
        );
    }
}
fn setup_mask(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    // All cells are frozen in a freshly started immutable preview. The first
    // revision change updates dirty bounds. Texture has no colour conversion.
    let mut image = Image::new_fill(
        Extent3d {
            width: MASK_SIDE as u32,
            height: MASK_SIDE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        &[255],
        TextureFormat::R8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    commands.insert_resource(LocalFrostMask {
        handle: images.add(image),
        revision: 0,
        materials: HashMap::new(),
        tint_materials: HashMap::new(),
        tree_marks: buffers.add(ShaderBuffer::from(vec![[0.0f32; 4]])),
        tree_slots: HashMap::new(),
        uploaded: (0, 0),
    });
}
// Shared, compact shader lookup. Slot zero is reserved for ordinary
// geometry. Each planting gets one header, regardless of its LOD or how
// many primitives it contains. No per-tree clone of a mesh or material.
fn pack_tree_marks(slots: &HashMap<u64, u32>, trees: &TreeMelt) -> Vec<[f32; 4]> {
    let mut packed = vec![[0f32; 4]; slots.len() + 1];
    // TreeMelt emits marks grouped by stable planting ID (BTreeMap).
    let mut marks = trees.marks().peekable();
    let mut records = Vec::new();
    while let Some(&(id, _, _)) = marks.peek() {
        records.clear();
        while let Some((_, p, r)) = marks.next_if(|m| m.0 == id) {
            records.push((p, r));
        }
        let Some(&slot) = slots.get(&id) else {
            continue;
        };
        let start = packed.len();
        // Bounds let the fragment skip groups of distant strokes without
        // dropping earlier thaw marks on frequently visited trees.
        records.sort_unstable_by(|a, b| a.0.y.total_cmp(&b.0.y));
        for group in records.chunks(12) {
            let mut lo = Vec3::splat(f32::INFINITY);
            let mut hi = Vec3::splat(f32::NEG_INFINITY);
            for &(p, r) in group {
                let ext = Vec3::new(r, r.min(0.42), r);
                lo = lo.min(p - ext);
                hi = hi.max(p + ext);
            }
            packed.push(lo.extend(group.len() as f32).to_array());
            packed.push(hi.extend(0.).to_array());
            packed.extend(group.iter().map(|(p, r)| p.extend(*r).to_array()));
        }
        packed[slot as usize] = [start as f32, packed.len() as f32, 0., 0.];
    }
    packed
}

fn refresh_tree_marks(
    trees: Res<TreeMelt>,
    mut state: ResMut<LocalFrostMask>,
    mut buffers: ResMut<Assets<ShaderBuffer>>,
) {
    let version = (trees.revision(), state.tree_slots.len());
    if version == state.uploaded || version.0 == 0 {
        return;
    }
    let Some(mut buffer) = buffers.get_mut(&state.tree_marks) else {
        return;
    };
    let packed = pack_tree_marks(&state.tree_slots, &trees);
    buffer.clear();
    buffer.extend_from_slice(&packed);
    state.uploaded = version;
}

fn world_coord(i: usize) -> f32 {
    -HALF + (i as f32 + 0.5) * STEP
}
fn pixel_index(v: f32) -> usize {
    ((v + HALF) / STEP).floor().clamp(0., MASK_SIDE as f32 - 1.) as usize
}
fn rasterize(
    bytes: &mut [u8],
    bounds: Option<(Vec2, Vec2)>,
    sample: impl Fn(f32, f32) -> f32,
) -> usize {
    let (xmin, zmin, xmax, zmax) =
        bounds.map_or((0, 0, MASK_SIDE - 1, MASK_SIDE - 1), |(lo, hi)| {
            // Include an extra texel on all edges so linear sampling cannot lose
            // a dirty cell at a quantization boundary.
            (
                pixel_index(lo.x - STEP),
                pixel_index(lo.y - STEP),
                pixel_index(hi.x + STEP),
                pixel_index(hi.y + STEP),
            )
        });
    let mut modified = 0;
    for z in zmin..=zmax {
        for x in xmin..=xmax {
            let val = (sample(world_coord(x), world_coord(z)).clamp(0., 1.) * 255.).round() as u8;
            let old = &mut bytes[z * MASK_SIDE + x];
            if *old != val {
                *old = val;
                modified += 1;
            }
        }
    }
    modified
}
fn refresh_mask(
    patch: Res<Patch>,
    mut state: ResMut<LocalFrostMask>,
    mut images: ResMut<Assets<Image>>,
) {
    if patch.revision == state.revision {
        return;
    }
    let Some(mut image) = images.get_mut(&state.handle) else {
        return;
    };
    let Some(bytes) = image.data.as_mut() else {
        return;
    };
    // If more than one revision was produced in a frame, the latest dirty
    // rectangle alone may not cover all prior changes. Fall back to the full
    // small visual atlas for correctness. Normal play only touches a dirty box.
    let bounds = if patch.revision == state.revision + 1 {
        patch.changed
    } else {
        None
    };
    let count = rasterize(bytes, bounds, |x, z| patch.frost(x, z));
    state.revision = patch.revision;
    if count > 0 {
        debug!(
            "FOREST_LOCAL_FROST revision={} texels={count}",
            patch.revision
        );
    }
}
// Contact tags use actual scene asset paths, not a generic root-name wildcard.
// Only explicit authored model families from the current preview are eligible.
// Small grass/flower cover, landscape, particles and unrelated studio assets
// must remain transparent to the local ground selection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ContactAsset {
    VillageFrost,
    Solid,
    NatureSolid,
    Other,
}

fn contact_asset(path: &AssetPath<'_>) -> ContactAsset {
    if path.label() != Some("Scene0") {
        return ContactAsset::Other;
    }
    let Some(path) = path.path().to_str() else {
        return ContactAsset::Other;
    };
    let path = path.replace('\\', "/");
    let Some(stem) = path.strip_suffix(".glb").and_then(|p| {
        let (stem, lod) = p.rsplit_once("_lod")?;
        matches!(lod, "0" | "1" | "2").then_some(stem)
    }) else {
        return ContactAsset::Other;
    };

    if let Some(stem) = stem.strip_prefix("forest/claude/villages/") {
        let (stem, frost) = stem
            .strip_suffix("_frost")
            .map_or((stem, false), |s| (s, true));
        let known = matches!(
            stem,
            "haeuser/huette_foerster"
                | "haeuser/huette_kraeuter"
                | "haeuser/huette_fischer"
                | "haeuser/huette_weber"
                | "haeuser/huette_ausguck"
                | "haeuser/huette_baecker"
                | "nebengebaeude/scheune"
                | "nebengebaeude/schuppen"
                | "details/wegweiser"
                | "details/dorfbogen"
                | "details/laternenmast"
                | "details/briefkasten"
                | "details/bank"
                | "details/brunnen"
                | "details/hochbeet"
                | "details/gartentor"
                | "details/zaun"
                | "details/zaun_pfosten"
                | "details/holzlager"
                | "details/hackklotz"
                | "details/handkarren"
                | "details/waescheleine"
                | "details/vogelhaus"
                | "details/veranda_modul"
                | "details/steg"
                | "details/ruderboot"
        );
        return if !known {
            ContactAsset::Other
        } else if frost {
            ContactAsset::VillageFrost
        } else {
            ContactAsset::Solid
        };
    }
    if let Some(stem) = stem.strip_prefix("forest/nature/") {
        return if matches!(
            stem,
            "conifers/pine_a"
                | "conifers/pine_b"
                | "conifers/pine_sparse"
                | "conifers/pine_sapling"
                | "conifers/creeping_mountain_pine"
                | "trees/birch_a"
                | "trees/birch_b"
                | "trees/broadleaf_canopy"
                | "trees/dead_tree"
                | "trees/frost_willow_a"
                | "trees/frost_willow_b"
                | "trees/frost_willow_c"
                | "trees/mountain_birch"
                | "rocks-deadwood/fallen_log"
                | "rocks-deadwood/root_stump"
                | "rocks-deadwood/mossy_glacial_boulder"
                | "rocks-deadwood/stone_a"
                | "rocks-deadwood/stone_b"
                | "rocks-deadwood/stone_cluster"
                | "rocks-deadwood/stone_tall"
                | "rocks-deadwood/basalt_cluster"
                | "rocks-deadwood/basalt_spire"
        ) {
            ContactAsset::NatureSolid
        } else {
            ContactAsset::Other
        };
    }
    if let Some(stem) = stem.strip_prefix("forest/claude/infrastructure/") {
        if matches!(
            stem,
            "base/models/homebase"
                | "supply/solarzelle"
                | "supply/speicher"
                | "supply/gasfeld"
                | "supply/gasanschluss"
                | "supply/pipeline"
                | "supply/pipe"
                | "supply/pipe_support"
                | "supply/coupling"
                | "robots/grosser_roboter"
                | "robots/kleiner_roboter"
                | "robots/helper"
        ) {
            return ContactAsset::Solid;
        }
    }
    ContactAsset::Other
}

fn scene_contact_tag(
    entity: Entity,
    asset: Option<ContactAsset>,
    direct_name: Option<&str>,
    authored_icicle: bool,
    canopy_anchor: bool,
    localized_snow: bool,
) -> Option<SceneContactTag> {
    let snow = || Some(SceneContactTag::SnowSurface(entity.to_bits()));
    match asset {
        Some(ContactAsset::VillageFrost) if authored_icicle || localized_snow => snow(),
        Some(ContactAsset::NatureSolid)
            if direct_name == Some("Canopy icicle") && canopy_anchor =>
        {
            snow()
        }
        Some(ContactAsset::Solid | ContactAsset::NatureSolid) => {
            Some(SceneContactTag::SolidBlocker)
        }
        // Generated meshes created by the preview itself, with no imported
        // WorldAsset root. Snow batch ID still describes only hit geometry;
        // the thaw caller must use the actual 3D hit, never clear a whole batch.
        None if direct_name == Some("Vegetation snow surface batch") => snow(),
        None if matches!(
            direct_name,
            Some("Terraced cabin approach step" | "Masonry foundation support")
        ) =>
        {
            Some(SceneContactTag::SolidBlocker)
        }
        _ => None,
    }
}
fn localize_overlay_materials(
    mut commands: Commands,
    candidates: Query<
        (
            Entity,
            &Mesh3d,
            &MeshMaterial3d<StandardMaterial>,
            &GlobalTransform,
        ),
        (With<Mesh3d>, Without<ClassifiedFrostMesh>),
    >,
    parents: Query<&ChildOf>,
    plants: Query<&NaturePlant>,
    names: Query<&Name>,
    scene_roots: Query<&WorldAssetRoot>,
    globals: Query<&GlobalTransform>,
    named_globals: Query<(Entity, &Name, &GlobalTransform)>,
    meshes: Res<Assets<Mesh>>,
    original: Res<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<LocalFrostMaterial>>,
    mut tint_materials: ResMut<Assets<LocalTintMaterial>>,
    mut state: ResMut<LocalFrostMask>,
) {
    let mut converted = 0;
    let mut tinted = 0;
    for (entity, mesh_handle, base_handle, mesh_global) in &candidates {
        let mut current = entity;
        let mut overlay = false;
        let mut tint = false;
        let mut nature = false;
        let mut icicle = false;
        let mut authored_icicle = false;
        let mut canopy_anchor = false;
        let mut contact_root = None;
        let mut support_node: Option<(String, Entity)> = None;
        let mut paired_root: Option<(String, Entity)> = None;
        // GLTF scenes may be loaded asynchronously, so walk the current
        // ancestor chain instead of assuming all descendants exist at startup.
        for _ in 0..24 {
            if contact_root.is_none() {
                if let Ok(root) = scene_roots.get(current) {
                    contact_root = Some(root.0.path().map_or(ContactAsset::Other, contact_asset));
                }
            }
            if let Ok(name) = names.get(current) {
                let name = name.as_str();
                if name.starts_with("Frost_") && support_node.is_none() {
                    support_node = Some((name.to_owned(), current));
                }
                authored_icicle |= name.starts_with("Eiszapfen_");
                canopy_anchor |= name == "Canopy icicle anchor";
                icicle |= name.starts_with("Eiszapfen_")
                    || name == "Canopy icicle anchor"
                    || name == "Canopy icicle";
                if name.starts_with("Woodland ")
                    || name.starts_with("Understory ")
                    || name.starts_with("Parked service art ")
                    || name == "Original Claude Homebase"
                {
                    tint = true;
                    nature = name.starts_with("Woodland ") || name.starts_with("Understory ");
                    break;
                }
                if let Some(stem) = name.strip_prefix("Village frost ") {
                    paired_root = Some((format!("Village {stem}"), current));
                    overlay = true;
                    break;
                }
            }
            let Ok(parent) = parents.get(current) else {
                break;
            };
            current = parent.parent();
        }
        let direct_name = names.get(entity).ok().map(Name::as_str);
        if let Some(tag) = scene_contact_tag(
            entity,
            contact_root,
            direct_name,
            authored_icicle,
            canopy_anchor,
            false,
        ) {
            commands.entity(entity).insert(tag);
        }
        // Authored hanging ice is animated on its actual anchor below, rather
        // than faded as a surface. It is intentionally excluded from the overlay shader.
        if (!overlay && !tint) || icicle {
            commands.entity(entity).insert(ClassifiedFrostMesh);
            continue;
        }
        let Some(mut base) = original.get(&base_handle.0).cloned() else {
            continue;
        };
        base.opaque_render_method = OpaqueRendererMethod::Forward;
        let id = base_handle.0.id();
        if tint {
            let tree = plants.get(current).ok().and_then(|plant| plant.frost_id);
            let coat = if let Some(key) = tree {
                let next = state.tree_slots.len() as u32 + 1;
                let slot = *state.tree_slots.entry(key).or_insert(next);
                commands.entity(entity).insert(MeshTag::new(slot));
                2u8
            } else {
                u8::from(nature)
            };
            let handle = if let Some(h) = state.tint_materials.get(&(id, coat)) {
                h.clone()
            } else {
                let h = tint_materials.add(LocalTintMaterial {
                    base,
                    extension: LocalTintExtension {
                        bounds: Vec4::new(HALF, 1., f32::from(coat), 1. / SPAN),
                        tree_marks: state.tree_marks.clone(),
                        mask: state.handle.clone(),
                    },
                });
                state.tint_materials.insert((id, coat), h.clone());
                h
            };
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert((MeshMaterial3d(handle), ClassifiedFrostMesh));
            tinted += 1;
            continue;
        }
        // This is an actual Frost_* plane, not a whole building centroid. The
        // authored node's local Y is its support normal, including tilted roofs.
        let Some((label, support_entity)) = support_node else {
            commands.entity(entity).insert(ClassifiedFrostMesh);
            warn!("FOREST_NORMAL_SNOW missing authored Frost_* support node");
            continue;
        };
        let Ok(support_global) = globals.get(support_entity) else {
            continue;
        };
        let Some(source_mesh) = meshes.get(&mesh_handle.0) else {
            continue;
        };
        let world_from_support = support_global.affine();
        let support_from_mesh = world_from_support.inverse() * mesh_global.affine();
        let Some((lo, hi)) = projected_bounds(source_mesh, support_from_mesh, world_from_support)
        else {
            warn!("FOREST_NORMAL_SNOW unsupported positions: {label}");
            commands.entity(entity).insert(ClassifiedFrostMesh);
            continue;
        };
        let base_root = if label.contains("Dach") {
            paired_root.and_then(|(name, root)| {
                let origin = globals.get(root).ok()?.translation();
                named_globals
                    .iter()
                    .filter(|(_, tag, tr)| {
                        tag.as_str() == name && tr.translation().distance_squared(origin) < 0.01
                    })
                    .min_by(|(_, _, a), (_, _, b)| {
                        a.translation()
                            .distance_squared(origin)
                            .total_cmp(&b.translation().distance_squared(origin))
                    })
                    .map(|(e, _, _)| e)
            })
        } else {
            None
        };
        let normal_snow = LocalSnowMesh {
            base_root,
            label,
            source: mesh_handle.0.clone(),
            support_from_mesh,
            mesh_from_support: support_from_mesh.inverse(),
            world_from_support,
            lo,
            hi,
            revision: 0,
            animated: None,
        };
        base.alpha_mode = AlphaMode::Opaque;
        let handle = if let Some(h) = state.materials.get(&id) {
            h.clone()
        } else {
            let h = materials.add(LocalFrostMaterial {
                base,
                extension: LocalFrostExtension {
                    bounds: Vec4::new(HALF, 0., 0., 1. / SPAN),
                    tree_marks: state.tree_marks.clone(),
                    mask: state.handle.clone(),
                },
            });
            state.materials.insert(id, h.clone());
            h
        };
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((MeshMaterial3d(handle), ClassifiedFrostMesh, normal_snow));
        if let Some(tag) = scene_contact_tag(
            entity,
            contact_root,
            direct_name,
            authored_icicle,
            canopy_anchor,
            true,
        ) {
            commands.entity(entity).insert(tag);
        }
        converted += 1;
    }
    // Nature detail switches tint a few meshes all the time; keep those quiet.
    if tinted > 0 && converted == 0 {
        debug!("FOREST_LOCAL_FROST tinted_primitives={tinted}");
    } else if converted > 0 {
        info!(
            "FOREST_LOCAL_FROST converted_overlay_primitives={converted} tinted_primitives={tinted} shared_materials={}",
            state.materials.len() + state.tint_materials.len()
        );
    }
}

// Only heat-touched authored shells get a private visual mesh. The frozen
// scene still uses shared authored geometry. Fixed support planes and source
// assets are never edited, so this cannot change physics or the source GLB.
#[derive(Component)]
struct LocalSnowMesh {
    base_root: Option<Entity>,
    label: String,
    source: Handle<Mesh>,
    support_from_mesh: Affine3A,
    mesh_from_support: Affine3A,
    world_from_support: Affine3A,
    lo: Vec2,
    hi: Vec2,
    revision: u64,
    animated: Option<AnimatedSnow>,
}
#[derive(Clone, Copy)]
struct SnowVertex {
    p: Vec3,
    n: Vec3,
    uv: Vec2,
    tangent: Vec4,
}
impl SnowVertex {
    fn midpoint(self, other: Self) -> Self {
        let t = self
            .tangent
            .truncate()
            .lerp(other.tangent.truncate(), 0.5)
            .normalize_or_zero();
        Self {
            p: self.p.lerp(other.p, 0.5),
            n: self.n.lerp(other.n, 0.5).normalize_or_zero(),
            uv: self.uv.lerp(other.uv, 0.5),
            tangent: t.extend(if self.tangent.w + other.tangent.w >= 0. {
                1.
            } else {
                -1.
            }),
        }
    }
}
struct AnimatedSnow {
    handle: Handle<Mesh>,
    rest: Vec<SnowVertex>,
    anchors: Vec<Vec2>,
    support_y: Vec<f32>,
    shown: Vec<f32>,
    target: Vec<f32>,
    active: bool,
}
const MAX_EDGE_M: f32 = 0.35;
const MAX_TESSELLATED_VERTICES: usize = 180_000;

fn projected_anchor(p: Vec3, support_from_mesh: Affine3A, world_from_support: Affine3A) -> Vec2 {
    let mut on = support_from_mesh.transform_point3(p);
    on.y = 0.;
    world_from_support.transform_point3(on).xz()
}
fn projected_bounds(
    mesh: &Mesh,
    support_from_mesh: Affine3A,
    world_from_support: Affine3A,
) -> Option<(Vec2, Vec2)> {
    let VertexAttributeValues::Float32x3(p) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)? else {
        return None;
    };
    if p.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = (Vec2::splat(f32::INFINITY), Vec2::splat(f32::NEG_INFINITY));
    for &pos in p {
        let a = projected_anchor(Vec3::from_array(pos), support_from_mesh, world_from_support);
        lo = lo.min(a);
        hi = hi.max(a);
    }
    Some((lo, hi))
}
// Partition any overlong edge. Shared original edges are subdivided on the
// same dyadic abscissae independently of neighbouring face orientation.
// This prevents a broad fan-triangle from interpolating across a whole roof.
fn split_triangle(
    tri: [SnowVertex; 3],
    world_from_mesh: Affine3A,
    out: &mut Vec<SnowVertex>,
    depth: u8,
) -> bool {
    if out.len() + 3 > MAX_TESSELLATED_VERTICES {
        return false;
    }
    let wp = tri.map(|v| world_from_mesh.transform_point3(v.p));
    let edges = [
        wp[0].distance_squared(wp[1]),
        wp[1].distance_squared(wp[2]),
        wp[2].distance_squared(wp[0]),
    ];
    let mut e = 0;
    if edges[1] > edges[e] {
        e = 1;
    }
    if edges[2] > edges[e] {
        e = 2;
    }
    if edges[e] <= MAX_EDGE_M * MAX_EDGE_M || depth >= 15 {
        out.extend_from_slice(&tri);
        return true;
    }
    let a = tri[e];
    let b = tri[(e + 1) % 3];
    let c = tri[(e + 2) % 3];
    let m = a.midpoint(b);
    split_triangle([a, m, c], world_from_mesh, out, depth + 1)
        && split_triangle([m, b, c], world_from_mesh, out, depth + 1)
}
fn tessellate(mesh: &Mesh, world_from_mesh: Affine3A) -> Option<Vec<SnowVertex>> {
    if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
        return None;
    }
    let VertexAttributeValues::Float32x3(p) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)? else {
        return None;
    };
    let VertexAttributeValues::Float32x3(n) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)? else {
        return None;
    };
    let VertexAttributeValues::Float32x2(uv) = mesh.attribute(Mesh::ATTRIBUTE_UV_0)? else {
        return None;
    };
    let VertexAttributeValues::Float32x4(t) = mesh.attribute(Mesh::ATTRIBUTE_TANGENT)? else {
        return None;
    };
    let src: Vec<_> = (0..p.len())
        .map(|i| SnowVertex {
            p: Vec3::from_array(p[i]),
            n: Vec3::from_array(n[i]),
            uv: Vec2::from_array(uv[i]),
            tangent: Vec4::from_array(t[i]),
        })
        .collect();
    let indices: Vec<_> = mesh
        .indices()
        .map_or_else(|| (0..src.len()).collect(), |i| i.iter().collect());
    let mut out = Vec::new();
    for t in indices.chunks_exact(3) {
        if !split_triangle(
            [src[t[0]], src[t[1]], src[t[2]]],
            world_from_mesh,
            &mut out,
            0,
        ) {
            return None;
        }
    }
    if out.is_empty() { None } else { Some(out) }
}
fn make_snow_mesh(rest: &[SnowVertex]) -> Mesh {
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_POSITION,
        rest.iter().map(|v| v.p.to_array()).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        rest.iter().map(|v| v.n.to_array()).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_UV_0,
        rest.iter().map(|v| v.uv.to_array()).collect::<Vec<_>>(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_TANGENT,
        rest.iter()
            .map(|v| v.tangent.to_array())
            .collect::<Vec<_>>(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1., 1., 1., 1.]; rest.len()]);
    mesh
}
// Install the private animated shell and its coverage-aware contact tag in
// the same system step. Untouched source assets do not use the generated
// shader coverage channel, and unrelated caps/icicles never call this helper.
fn install_animated_snow_mesh(
    meshes: &mut Assets<Mesh>,
    mesh3d: &mut Mesh3d,
    contact: Option<&mut SceneContactTag>,
    rest: &[SnowVertex],
) -> Handle<Mesh> {
    let mesh = make_snow_mesh(rest);
    let coverage_populated = matches!(
        mesh.attribute(Mesh::ATTRIBUTE_COLOR),
        Some(VertexAttributeValues::Float32x4(colors))
            if !colors.is_empty() && colors.len() == rest.len()
    );
    let handle = meshes.add(mesh);
    mesh3d.0 = handle.clone();
    if coverage_populated {
        if let Some(tag) = contact {
            // Preserve the verified direct surface identity. An untagged or
            // solid mesh is not made thawable by animation alone.
            if let SceneContactTag::SnowSurface(id) = *tag {
                *tag = SceneContactTag::ShaderVertexAlpha(id);
            }
        }
    }
    handle
}
fn bilinear_mask(bytes: &[u8], world: Vec2) -> f32 {
    if world.x < -HALF || world.x >= HALF || world.y < -HALF || world.y >= HALF {
        return 1.;
    }
    // Same texel centres and reconstruction as the visual atlas. All samples
    // derive from the authoritative frost field; no local random holes.
    let p = ((world + Vec2::splat(HALF)) / STEP - Vec2::splat(0.5))
        .clamp(Vec2::ZERO, Vec2::splat((MASK_SIDE - 1) as f32));
    let x = p.x.floor() as usize;
    let z = p.y.floor() as usize;
    let x1 = (x + 1).min(MASK_SIDE - 1);
    let z1 = (z + 1).min(MASK_SIDE - 1);
    let fx = p.x.fract();
    let fz = p.y.fract();
    let a = bytes[z * MASK_SIDE + x] as f32;
    let b = bytes[z * MASK_SIDE + x1] as f32;
    let c = bytes[z1 * MASK_SIDE + x] as f32;
    let d = bytes[z1 * MASK_SIDE + x1] as f32;
    ((a + (b - a) * fx) * (1. - fz) + (c + (d - c) * fx) * fz) / 255.
}

// A support ray is orthogonal to the authored roof plane; it intersects the
// actual paired, unmodified GLB mesh. A local grid eliminates full mesh scans
// per vertex. Only candidate faces within the actual snow shell's vertical
// extent are considered, preventing distant roof/ground/chimney hits.
const SUPPORT_CELL: f32 = 0.30;
fn support_cell(p: Vec2) -> (i32, i32) {
    (
        (p.x / SUPPORT_CELL).floor() as i32,
        (p.y / SUPPORT_CELL).floor() as i32,
    )
}
fn support_intersection(tri: [Vec3; 3], p: Vec2) -> Option<f32> {
    let a = tri[0];
    let ab = tri[1] - a;
    let ac = tri[2] - a;
    let d = p - a.xz();
    let det = ab.x * ac.z - ab.z * ac.x;
    if det.abs() < 1e-8 {
        return None;
    }
    let u = (d.x * ac.z - d.y * ac.x) / det;
    let v = (ab.x * d.y - ab.z * d.x) / det;
    (u >= -0.00001 && v >= -0.00001 && u + v <= 1.00001).then_some(a.y + u * ab.y + v * ac.y)
}
fn roof_support_heights(
    rest: &[SnowVertex],
    s: &LocalSnowMesh,
    children: &Query<&Children>,
    base_meshes: &Query<(&Mesh3d, &GlobalTransform), Without<LocalSnowMesh>>,
    meshes: &Assets<Mesh>,
) -> Vec<f32> {
    let Some(root) = s.base_root else {
        warn!(
            "FOREST_NORMAL_SNOW roof_support_missing_pair plane={}",
            s.label
        );
        return vec![0.; rest.len()];
    };
    let local: Vec<_> = rest
        .iter()
        .map(|v| s.support_from_mesh.transform_point3(v.p))
        .collect();
    let mut lo = Vec3::splat(f32::INFINITY);
    let mut hi = Vec3::splat(f32::NEG_INFINITY);
    for &p in &local {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    // The exported roof surface extends to its authored embedded underside.
    // Allow a small band below that underside for the supporting roof board;
    // above the upper shell only a tiny numerical margin is accepted.
    let ylo = lo.y - 0.06;
    let yhi = hi.y + 0.02;
    let support_from_world = s.world_from_support.inverse();
    let mut triangles = Vec::new();
    let mut bins: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for entity in std::iter::once(root).chain(children.iter_descendants(root)) {
        let Ok((handle, global)) = base_meshes.get(entity) else {
            continue;
        };
        let Some(mesh) = meshes.get(&handle.0) else {
            continue;
        };
        if mesh.primitive_topology() != PrimitiveTopology::TriangleList {
            continue;
        }
        let Some(VertexAttributeValues::Float32x3(src)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            continue;
        };
        let to_support = support_from_world * global.affine();
        let pts: Vec<_> = src
            .iter()
            .map(|v| to_support.transform_point3(Vec3::from_array(*v)))
            .collect();
        let indices: Vec<_> = mesh
            .indices()
            .map_or_else(|| (0..pts.len()).collect(), |idx| idx.iter().collect());
        for ii in indices.chunks_exact(3) {
            let tri = [pts[ii[0]], pts[ii[1]], pts[ii[2]]];
            let a = tri[0].min(tri[1]).min(tri[2]);
            let b = tri[0].max(tri[1]).max(tri[2]);
            if a.x > hi.x || b.x < lo.x || a.z > hi.z || b.z < lo.z || a.y > yhi || b.y < ylo {
                continue;
            }
            // Top/bottom shingle facets are approximately parallel to the
            // support plane; exclude near-vertical walls/edge-on triangles.
            let n = (tri[1] - tri[0]).cross(tri[2] - tri[0]).normalize_or_zero();
            if n.y.abs() < 0.35 {
                continue;
            }
            let idx = triangles.len();
            triangles.push(tri);
            let (x0, z0) = support_cell(a.xz().max(lo.xz()));
            let (x1, z1) = support_cell(b.xz().min(hi.xz()));
            for z in z0..=z1 {
                for x in x0..=x1 {
                    bins.entry((x, z)).or_default().push(idx);
                }
            }
        }
    }
    let mut hit = 0;
    let mut support_min = f32::INFINITY;
    let mut support_max = f32::NEG_INFINITY;
    let mut sum = 0.;
    let y = local
        .iter()
        .map(|p| {
            let found = bins.get(&support_cell(p.xz())).and_then(|list| {
                list.iter()
                    .filter_map(|&i| support_intersection(triangles[i], p.xz()))
                    .filter(|v| *v >= ylo && *v <= yhi)
                    .max_by(f32::total_cmp)
            });
            if let Some(h) = found {
                hit += 1;
                support_min = support_min.min(h);
                support_max = support_max.max(h);
                sum += h;
                h
            } else {
                0.
            }
        })
        .collect::<Vec<_>>();
    if hit > 0 {
        info!(
            "FOREST_NORMAL_SNOW roof_support plane={} actual_hits={hit}/{} candidate_triangles={} min_m={support_min:.3} max_m={support_max:.3} mean_m={:.3} authored_datum_fallback={}",
            s.label,
            rest.len(),
            triangles.len(),
            sum / hit as f32,
            rest.len() - hit
        );
    } else {
        warn!("FOREST_NORMAL_SNOW roof_support_no_hit plane={}", s.label);
    }
    y
}
fn shrink_toward_support(
    p: Vec3,
    amount: f32,
    support_y: f32,
    support_from_mesh: Affine3A,
    mesh_from_support: Affine3A,
) -> Vec3 {
    // At 100% retain exact authored position, including tiny embedded edges;
    // at 0% approach the actual supporting tile surface at this same x/z.
    // No tint, texture, rim or tangent-plane motion is used for melting.
    let amount = amount.clamp(0., 1.);
    if amount == 1. {
        return p;
    }
    let mut q = support_from_mesh.transform_point3(p);
    q.y = support_y + (q.y - support_y) * amount;
    mesh_from_support.transform_point3(q)
}
#[cfg(test)]
fn shrink_point(
    p: Vec3,
    amount: f32,
    support_from_mesh: Affine3A,
    mesh_from_support: Affine3A,
) -> Vec3 {
    let mut local = support_from_mesh.transform_point3(p);
    // Keep x/z of each projected anchor exactly fixed. Both top and tiny
    // embedded underside move toward y=0 along the authored support normal.
    local.y *= amount.clamp(0., 1.);
    mesh_from_support.transform_point3(local)
}
fn update_normal_snow(
    time: Res<Time>,
    patch: Res<Patch>,
    atlas: Res<LocalFrostMask>,
    images: Res<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut snow: Query<
        (
            &mut Mesh3d,
            &mut LocalSnowMesh,
            Option<&mut SceneContactTag>,
        ),
        With<LocalSnowMesh>,
    >,
    children: Query<&Children>,
    base_meshes: Query<(&Mesh3d, &GlobalTransform), Without<LocalSnowMesh>>,
) {
    let Some(bytes) = images.get(&atlas.handle).and_then(|i| i.data.as_ref()) else {
        return;
    };
    let mut touched = 0;
    let mut vertices = 0;
    for (mut mesh3d, mut s, mut contact) in &mut snow {
        let (plane, from_plane) = (s.support_from_mesh, s.mesh_from_support);
        if s.revision != patch.revision {
            let dirty = if patch.revision == s.revision + 1 {
                patch.changed
            } else {
                None
            };
            s.revision = patch.revision;
            if dirty.is_none_or(|(lo, hi)| {
                s.lo.x <= hi.x + STEP
                    && s.hi.x >= lo.x - STEP
                    && s.lo.y <= hi.y + STEP
                    && s.hi.y >= lo.y - STEP
            }) {
                if s.animated.is_none() {
                    let Some(rest) = meshes
                        .get(&s.source)
                        .and_then(|m| tessellate(m, s.world_from_support * s.support_from_mesh))
                    else {
                        warn!(
                            "FOREST_NORMAL_SNOW tessellation unsupported/cap: {}",
                            s.label
                        );
                        continue;
                    };
                    let anchors: Vec<_> = rest
                        .iter()
                        .map(|v| projected_anchor(v.p, plane, s.world_from_support))
                        .collect();
                    let targets: Vec<_> =
                        anchors.iter().map(|&a| bilinear_mask(bytes, a)).collect();
                    if targets.iter().all(|&a| a >= 0.99999) {
                        continue;
                    }
                    let support_y = if s.label.contains("Dach") {
                        roof_support_heights(&rest, &s, &children, &base_meshes, &meshes)
                    } else {
                        vec![0.; rest.len()]
                    };
                    let h = install_animated_snow_mesh(
                        &mut meshes,
                        &mut mesh3d,
                        contact.as_deref_mut(),
                        &rest,
                    );
                    let count = rest.len();
                    s.animated = Some(AnimatedSnow {
                        handle: h,
                        rest,
                        anchors,
                        support_y,
                        shown: vec![1.; count],
                        target: targets,
                        active: true,
                    });
                } else if let Some(a) = s.animated.as_mut() {
                    for (dst, &anchor) in a.target.iter_mut().zip(&a.anchors) {
                        *dst = bilinear_mask(bytes, anchor);
                    }
                    a.active = true;
                }
                if let Some(a) = &s.animated {
                    let min = a.target.iter().copied().fold(1., f32::min);
                    let max = a.target.iter().copied().fold(0., f32::max);
                    let mean = a.target.iter().sum::<f32>() / a.target.len() as f32;
                    if s.label.contains("Dach") {
                        info!(
                            "FOREST_NORMAL_SNOW plane={} revision={} vertices={} target_thickness_ratio_min={min:.3} max={max:.3} mean={mean:.3}",
                            s.label,
                            s.revision,
                            a.rest.len()
                        );
                    }
                }
            }
        }
        if !s.animated.as_ref().is_some_and(|a| a.active) {
            continue;
        }
        let label = s.label.clone();
        let revision = s.revision;
        let anchor = s.world_from_support.translation;
        let anchor = Vec3::from(anchor).xz();
        let Some(a) = s.animated.as_mut() else {
            continue;
        };
        if !a.active {
            continue;
        }
        let mut moving = false;
        let dt = (time.delta_secs().min(0.08) * 3.).max(0.);
        for (f, &t) in a.shown.iter_mut().zip(&a.target) {
            let delta = t - *f;
            if delta.abs() > 0.00001 {
                *f += delta.signum() * dt.min(delta.abs());
                moving |= (*f - t).abs() > 0.00001;
            }
        }
        let mut pos: Vec<_> = a
            .rest
            .iter()
            .zip(&a.shown)
            .zip(&a.support_y)
            .map(|((v, &amount), &support)| {
                shrink_toward_support(v.p, amount, support, plane, from_plane)
            })
            .collect();
        // Re-orient the original smooth normals and tangents with each
        // deformed triangle's geometric normal. Original UV coordinates and
        // tangent handedness stay unchanged. Fully collapsed faces need no
        // lighting; the fragment coverage channel clips them.
        let mut normal = Vec::with_capacity(pos.len());
        let mut tangents = Vec::with_capacity(pos.len());
        for (rest, deformed) in a.rest.chunks_exact(3).zip(pos.chunks_exact(3)) {
            let old = (rest[1].p - rest[0].p)
                .cross(rest[2].p - rest[0].p)
                .normalize_or_zero();
            let new = (deformed[1] - deformed[0])
                .cross(deformed[2] - deformed[0])
                .normalize_or_zero();
            let q = if old.length_squared() > 0.5 && new.length_squared() > 0.5 {
                Quat::from_rotation_arc(old, new)
            } else {
                Quat::IDENTITY
            };
            for v in rest {
                normal.push((q * v.n).normalize_or_zero().to_array());
                tangents.push(
                    (q * v.tangent.truncate())
                        .normalize_or_zero()
                        .extend(v.tangent.w)
                        .to_array(),
                );
            }
        }
        if !moving && label.contains("Dach") {
            let mut min_ratio = 1.0f32;
            let mut max_ratio = 0.0f32;
            let mut max_before = 0.0f32;
            let mut max_after = 0.0f32;
            let mut tangential_error = 0.0f32;
            for ((v, &p), &support) in a.rest.iter().zip(&pos).zip(&a.support_y) {
                let before = plane.transform_point3(v.p);
                let after = plane.transform_point3(p);
                max_before = max_before.max((before.y - support).abs());
                max_after = max_after.max((after.y - support).abs());
                tangential_error = tangential_error.max((before.xz() - after.xz()).length());
                if (before.y - support).abs() > 0.012 {
                    let r = ((after.y - support) / (before.y - support)).abs();
                    min_ratio = min_ratio.min(r);
                    max_ratio = max_ratio.max(r);
                }
            }
            info!(
                "FOREST_NORMAL_SNOW settled plane={} revision={} anchor_xz={:.2},{:.2} actual_thickness_ratio_min={min_ratio:.3} max={max_ratio:.3} max_authored_m={max_before:.3} max_remaining_m={max_after:.3} tangential_error_m={tangential_error:.7}",
                label, revision, anchor.x, anchor.y
            );
        }
        let Some(mut mesh) = meshes.get_mut(&a.handle) else {
            continue;
        };
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_POSITION,
            pos.drain(..).map(|p| p.to_array()).collect::<Vec<_>>(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normal);
        mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
        // Alpha is not transparency. The opaque shader reads this value only
        // to discard fully collapsed surfaces at the support plane.
        mesh.insert_attribute(
            Mesh::ATTRIBUTE_COLOR,
            a.shown.iter().map(|&f| [1., 1., 1., f]).collect::<Vec<_>>(),
        );
        a.active = moving;
        touched += 1;
        vertices += a.rest.len();
    }
    if touched > 0 {
        trace!("FOREST_NORMAL_SNOW updated={touched} vertices={vertices}");
    }
}
fn register_icicles(
    mut commands: Commands,
    candidates: Query<
        (Entity, &Name, &Transform, &GlobalTransform),
        (Without<LocalIcicle>, Added<Name>),
    >,
) {
    for (entity, name, tr, global) in &candidates {
        let name = name.as_str();
        if name.starts_with("Eiszapfen_") || name == "Canopy icicle anchor" {
            commands.entity(entity).insert(LocalIcicle {
                original_scale: tr.scale,
                world_anchor: global.translation().xz(),
                shown: 1.,
                target: 1.,
                revision: u64::MAX,
            });
        }
    }
}
fn update_icicles(
    time: Res<Time>,
    patch: Res<Patch>,
    mut icicles: Query<(&mut Transform, Option<&mut Visibility>, &mut LocalIcicle)>,
) {
    for (mut tr, vis, mut ice) in &mut icicles {
        if ice.revision != patch.revision {
            ice.revision = patch.revision;
            ice.target = patch.frost(ice.world_anchor.x, ice.world_anchor.y);
        }
        if (ice.target - ice.shown).abs() < 0.0001 {
            continue;
        }
        let delta = ice.target - ice.shown;
        ice.shown += delta.signum() * (time.delta_secs().min(0.08) * 2.1).min(delta.abs());
        tr.scale = Vec3::new(
            ice.original_scale.x,
            ice.original_scale.y * ice.shown.max(0.001),
            ice.original_scale.z,
        );
        if let Some(mut vis) = vis {
            *vis = if ice.shown < 0.012 {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tree_buffer_keeps_height_and_owner_across_multiple_groups() {
        let id = 0xe281_0000_0000_0001;
        let mut trees = TreeMelt::default();
        trees.restore((0..13).map(|i| (id, Vec3::Y * i as f32, 0.5)));
        let packed = pack_tree_marks(&HashMap::from([(id, 2), (id + 1, 1)]), &trees);
        assert_eq!(packed[1], [0.; 4]);
        assert_eq!(packed[2], [3., 20., 0., 0.]);
        assert_eq!(packed[3], [-0.5, -0.42, -0.5, 12.]);
        assert_eq!(packed[19], [0., 12., 0., 0.5]);
    }

    #[test]
    fn exact_world_asset_paths_not_scene_root_name_wildcards() {
        let classify = |p| contact_asset(&AssetPath::parse(p));
        assert_eq!(
            classify("forest/claude/villages/haeuser/huette_foerster_lod0.glb#Scene0"),
            ContactAsset::Solid
        );
        assert_eq!(
            classify("forest/claude/villages/nebengebaeude/scheune_frost_lod1.glb#Scene0"),
            ContactAsset::VillageFrost
        );
        assert_eq!(
            classify("forest/nature/trees/birch_a_lod2.glb#Scene0"),
            ContactAsset::NatureSolid
        );
        // Stale Claude vegetation paths are not trusted as original contacts.
        for prefix in ["forest/claude/nature/", "forest/claude/vegetation/"] {
            let old = format!("{prefix}trees/birch_a_lod2.glb#Scene0");
            assert_eq!(
                contact_asset(&AssetPath::parse(old.as_str())),
                ContactAsset::Other
            );
        }
        assert_eq!(
            classify("forest/claude/infrastructure/base/models/homebase_lod0.glb#Scene0"),
            ContactAsset::Solid
        );
        assert_eq!(
            classify("forest/nature/groundcover/models/grass_a_lod0.glb#Scene0"),
            ContactAsset::Other
        );
        assert_eq!(
            classify("forest/claude/villages/haeuser/unapproved_lod0.glb#Scene0"),
            ContactAsset::Other
        );
        assert_eq!(
            classify("forest/nature/trees/birch_a_lod0.glb#Mesh0"),
            ContactAsset::Other
        );
        assert_eq!(
            classify("studio/villages/haeuser/huette_foerster_lod0.glb#Scene0"),
            ContactAsset::Other
        );
    }

    #[test]
    fn only_actual_local_snow_or_authored_icicle_is_warmable() {
        let mut world = World::new();
        let a = world.spawn_empty().id();
        let b = world.spawn_empty().id();
        let tag = |e, k, name, ice, canopy, snow| scene_contact_tag(e, k, name, ice, canopy, snow);
        assert_eq!(
            tag(
                a,
                Some(ContactAsset::VillageFrost),
                None,
                false,
                false,
                false
            ),
            None
        );
        assert_eq!(
            tag(
                a,
                Some(ContactAsset::VillageFrost),
                None,
                false,
                false,
                true
            ),
            Some(SceneContactTag::SnowSurface(a.to_bits()))
        );
        assert_eq!(
            tag(
                b,
                Some(ContactAsset::VillageFrost),
                None,
                true,
                false,
                false
            ),
            Some(SceneContactTag::SnowSurface(b.to_bits()))
        );
        assert_ne!(
            tag(
                a,
                Some(ContactAsset::VillageFrost),
                None,
                false,
                false,
                true
            ),
            tag(
                b,
                Some(ContactAsset::VillageFrost),
                None,
                false,
                false,
                true
            )
        );
        assert_eq!(
            tag(
                a,
                Some(ContactAsset::Solid),
                Some("Frost_Dach"),
                true,
                false,
                true
            ),
            Some(SceneContactTag::SolidBlocker)
        );
        assert_eq!(
            tag(
                a,
                Some(ContactAsset::NatureSolid),
                Some("Canopy icicle"),
                false,
                true,
                false
            ),
            Some(SceneContactTag::SnowSurface(a.to_bits()))
        );
        assert_eq!(
            tag(
                a,
                Some(ContactAsset::NatureSolid),
                Some("Canopy icicle"),
                false,
                false,
                false
            ),
            Some(SceneContactTag::SolidBlocker)
        );
        assert_eq!(
            tag(
                a,
                None,
                Some("Vegetation snow surface batch"),
                false,
                false,
                false
            ),
            Some(SceneContactTag::SnowSurface(a.to_bits()))
        );
        assert_eq!(
            tag(
                a,
                Some(ContactAsset::Other),
                Some("Vegetation snow surface batch"),
                false,
                false,
                false
            ),
            None
        );
        for name in [
            "Heat marker",
            "Ground snow",
            "Steam puff",
            "Village fake",
            "Woodland fake",
            "Canopy icicle",
        ] {
            assert_eq!(tag(a, None, Some(name), false, false, false), None);
        }
        assert_eq!(
            tag(
                a,
                None,
                Some("Terraced cabin approach step"),
                false,
                false,
                false
            ),
            Some(SceneContactTag::SolidBlocker)
        );
    }
    #[test]
    fn actual_generated_snow_asset_promotes_only_existing_snow_tag() {
        let rest = [Vec3::ZERO, Vec3::X, Vec3::Z].map(|p| SnowVertex {
            p,
            n: Vec3::Y,
            uv: Vec2::ZERO,
            tangent: Vec4::new(1., 0., 0., 1.),
        });
        let mut meshes = Assets::<Mesh>::default();
        let mut authored = make_snow_mesh(&rest);
        authored.remove_attribute(Mesh::ATTRIBUTE_COLOR);
        let source = meshes.add(authored);
        let mut mesh3d = Mesh3d(source.clone());
        let mut contact = SceneContactTag::SnowSurface(42);
        assert!(
            meshes
                .get(&source)
                .unwrap()
                .attribute(Mesh::ATTRIBUTE_COLOR)
                .is_none()
        );
        assert_eq!(contact, SceneContactTag::SnowSurface(42));
        let animated =
            install_animated_snow_mesh(&mut meshes, &mut mesh3d, Some(&mut contact), &rest);
        assert_eq!(mesh3d.0, animated);
        assert_ne!(animated, source);
        assert_eq!(contact, SceneContactTag::ShaderVertexAlpha(42));
        assert!(
            matches!(meshes.get(&animated).unwrap().attribute(Mesh::ATTRIBUTE_COLOR),
            Some(VertexAttributeValues::Float32x4(colors)) if colors.len()==3 && colors.iter().all(|c|c[3]==1.))
        );
        assert!(
            meshes
                .get(&source)
                .unwrap()
                .attribute(Mesh::ATTRIBUTE_COLOR)
                .is_none()
        );
        // Subsequent installation preserves identity; opaque non-snow tags
        // never become local snow just because a mesh happens to have colors.
        install_animated_snow_mesh(&mut meshes, &mut mesh3d, Some(&mut contact), &rest);
        assert_eq!(contact, SceneContactTag::ShaderVertexAlpha(42));
        let mut blocker = SceneContactTag::SolidBlocker;
        install_animated_snow_mesh(&mut meshes, &mut mesh3d, Some(&mut blocker), &rest);
        assert_eq!(blocker, SceneContactTag::SolidBlocker);
        install_animated_snow_mesh(&mut meshes, &mut mesh3d, None, &rest);
        let mut untouched = SceneContactTag::SnowSurface(13);
        install_animated_snow_mesh(&mut meshes, &mut mesh3d, Some(&mut untouched), &[]);
        assert_eq!(untouched, SceneContactTag::SnowSurface(13));
    }
    #[test]
    fn tilted_surface_shrinks_only_along_support_normal() {
        let transform = Affine3A::from_scale_rotation_translation(
            Vec3::ONE,
            Quat::from_rotation_x(0.65),
            Vec3::new(4., 8., 12.),
        );
        let support_from_mesh = transform.inverse();
        let base = Vec3::new(1.7, 0., -0.8);
        let snow = transform.transform_point3(base + Vec3::Y * 0.3);
        let world_base = transform.transform_point3(base);
        let normal = transform.transform_vector3(Vec3::Y).normalize();
        for (f, want) in [(1., 0.3), (0.5, 0.15), (0., 0.)] {
            let result = shrink_point(snow, f, support_from_mesh, transform);
            let displacement = result - world_base;
            assert!((displacement.dot(normal) - want).abs() < 0.00001);
            assert!((displacement - normal * want).length() < 0.00001);
        }
        // The exact E246 roof has shingle relief above the original datum.
        // Verify a measured support at +.12m: halfway between .30 and .12
        // is .21 (never passes through the shingle), with no tangential move.
        for (f, want) in [(1., 0.30), (0.5, 0.21), (0., 0.12)] {
            let result = shrink_toward_support(snow, f, 0.12, support_from_mesh, transform);
            let displacement = result - world_base;
            assert!((displacement.dot(normal) - want).abs() < 0.00001);
            assert!((displacement - normal * want).length() < 0.00001);
        }
        let tile = [
            Vec3::new(0., 0.12, 0.),
            Vec3::new(1., 0.22, 0.),
            Vec3::new(0., 0.12, 1.),
        ];
        assert!((support_intersection(tile, Vec2::new(0.5, 0.2)).unwrap() - 0.17).abs() < 0.00001);
        assert!(support_intersection(tile, Vec2::new(0.8, 0.8)).is_none());
        let v = |p| SnowVertex {
            p,
            n: Vec3::Y,
            uv: Vec2::ZERO,
            tangent: Vec4::X,
        };
        let mut out = Vec::new();
        assert!(split_triangle(
            [v(Vec3::ZERO), v(Vec3::X * 4.), v(Vec3::Z * 5.)],
            Affine3A::IDENTITY,
            &mut out,
            0
        ));
        assert!(out.len() > 3);
        assert!(
            out.chunks_exact(3)
                .all(|t| t[0].p.distance(t[1].p) <= MAX_EDGE_M + 0.00001
                    && t[1].p.distance(t[2].p) <= MAX_EDGE_M + 0.00001
                    && t[2].p.distance(t[0].p) <= MAX_EDGE_M + 0.00001)
        );
    }
    #[test]
    fn one_house_side_melts_without_other_side() {
        let mut frost = vec![255; MASK_SIDE * MASK_SIDE];
        let read = |b: &[u8], x: f32, z: f32| b[pixel_index(z) * MASK_SIDE + pixel_index(x)];
        let changed = rasterize(
            &mut frost,
            Some((Vec2::new(-8., -6.), Vec2::new(4., 6.))),
            |x, z| {
                if Vec2::new(x + 6., z).length() < 6.0 {
                    0.0
                } else {
                    1.0
                }
            },
        );
        assert!(changed > 0 && changed < MASK_SIDE * MASK_SIDE / 20);
        assert_eq!(read(&frost, -4., 0.), 0);
        assert_eq!(read(&frost, 4., 0.), 255);
        assert_eq!(read(&frost, 30., 0.), 255);
        // A second local hit may update adjacent areas but never refreeze the
        // existing untouched atlas region or delete the other roof half.
        rasterize(
            &mut frost,
            Some((Vec2::new(-6., -2.), Vec2::new(-2., 2.))),
            |_, _| 0.25,
        );
        assert_eq!(read(&frost, -4., 0.), 64);
        assert_eq!(read(&frost, 4., 0.), 255);
    }
}
