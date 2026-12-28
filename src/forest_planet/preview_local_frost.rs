//! E247 native preview visual frost. One authoritative world-space texture is
//! shared by every authored frost overlay; the shader tests actual fragments,
//! not roots or material classes. Never changes terrain or collision.
use crate::{HALF, Patch};
use bevy::{
    asset::{AssetId, RenderAssetUsages},
    image::{ImageSampler, ImageSamplerDescriptor},
    material::OpaqueRendererMethod,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat},
    shader::ShaderRef,
    transform::TransformSystems,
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
    tint_materials: HashMap<AssetId<StandardMaterial>, Handle<LocalTintMaterial>>,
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
                register_icicles,
                update_icicles,
            )
                .chain()
                .after(TransformSystems::Propagate),
        );
    }
}
fn setup_mask(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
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
    });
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
fn localize_overlay_materials(
    mut commands: Commands,
    candidates: Query<
        (Entity, &MeshMaterial3d<StandardMaterial>),
        (With<Mesh3d>, Without<ClassifiedFrostMesh>),
    >,
    parents: Query<&ChildOf>,
    names: Query<&Name>,
    original: Res<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<LocalFrostMaterial>>,
    mut tint_materials: ResMut<Assets<LocalTintMaterial>>,
    mut state: ResMut<LocalFrostMask>,
) {
    let mut converted = 0;
    let mut tinted = 0;
    for (entity, base_handle) in &candidates {
        let mut current = entity;
        let mut overlay = false;
        let mut tint = false;
        let mut icicle = false;
        // GLTF scenes may be loaded asynchronously, so walk the current
        // ancestor chain instead of assuming all descendants exist at startup.
        for _ in 0..24 {
            if let Ok(name) = names.get(current) {
                let name = name.as_str();
                icicle |= name.starts_with("Eiszapfen_")
                    || name == "Canopy icicle anchor"
                    || name == "Canopy icicle";
                if name.starts_with("Woodland ")
                    || name.starts_with("Understory ")
                    || name.starts_with("Parked service art ")
                    || name == "Original Claude Homebase"
                {
                    tint = true;
                    break;
                }
                if name.starts_with("Village frost ") {
                    overlay = true;
                    break;
                }
            }
            let Ok(parent) = parents.get(current) else {
                break;
            };
            current = parent.parent();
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
            let handle = if let Some(h) = state.tint_materials.get(&id) {
                h.clone()
            } else {
                let h = tint_materials.add(LocalTintMaterial {
                    base,
                    extension: LocalTintExtension {
                        bounds: Vec4::new(HALF, 1., 0., 1. / SPAN),
                        mask: state.handle.clone(),
                    },
                });
                state.tint_materials.insert(id, h.clone());
                h
            };
            commands
                .entity(entity)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert((MeshMaterial3d(handle), ClassifiedFrostMesh));
            tinted += 1;
            continue;
        }
        // Render the authored thin frost shell as an ordinary transparent PBR
        // layer. It keeps depth-testing against the opaque, shadow-casting
        // base roof, but never writes an opaque depth for partially melted
        // fragments. Authored frost materials use opaque, single-sided meshes.
        base.alpha_mode = AlphaMode::Blend;
        let handle = if let Some(h) = state.materials.get(&id) {
            h.clone()
        } else {
            let h = materials.add(LocalFrostMaterial {
                base,
                extension: LocalFrostExtension {
                    bounds: Vec4::new(HALF, 0., 0., 1. / SPAN),
                    mask: state.handle.clone(),
                },
            });
            state.materials.insert(id, h.clone());
            h
        };
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((MeshMaterial3d(handle), ClassifiedFrostMesh));
        converted += 1;
    }
    if converted > 0 || tinted > 0 {
        info!(
            "FOREST_LOCAL_FROST converted_overlay_primitives={converted} tinted_primitives={tinted} shared_materials={}",
            state.materials.len() + state.tint_materials.len()
        );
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
