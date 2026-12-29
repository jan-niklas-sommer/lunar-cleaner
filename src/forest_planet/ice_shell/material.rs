//! The cold and melting skins share these two forward materials. No
//! transmission pass, no environment camera and no new shadow silhouette.
use bevy::{
    camera::visibility::VisibilityRange,
    material::OpaqueRendererMethod,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
#[path = "settings.rs"]
mod settings;
pub(crate) use settings::IceSettings;
const SHADER: &str = "forest_preview/ice_shell.wesl";

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub(crate) struct Ice {
    /// opacity, perceptual roughness, crystal accent, distance pass
    #[uniform(100)]
    optics: Vec4,
}
impl MaterialExtension for Ice {
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
    fn enable_oit() -> bool {
        false
    }
}
pub(crate) type IceMaterial = ExtendedMaterial<StandardMaterial, Ice>;

#[derive(Resource, Clone)]
pub(crate) struct IcePalette {
    pub settings: IceSettings,
    pub near: Handle<IceMaterial>,
    pub distant: Handle<IceMaterial>,
    pub level: usize,
    pub shader: Handle<Shader>,
}
// These are permanent passes on the shell itself, never a lease on the
// underlying GLB. Three profiles use at most six distinct uniform slots in
// addition to the 32 fixed E256 phases, regardless of the instance count.
#[derive(Component)]
struct IcePass {
    entity: Entity,
    distant: bool,
}

/// Only admit the exact issued pass, current material and current margins.
/// An unrelated entity with an identical distance or a copied material must
/// still fail the native terrain, decor and fleet lease checks.
pub(crate) fn owns_ice_range(world: &World, e: Entity, range: &VisibilityRange) -> bool {
    let Some(pass) = world.get::<IcePass>(e) else {
        return false;
    };
    let Some(palette) = world.get_resource::<IcePalette>() else {
        return false;
    };
    let material = if pass.distant {
        &palette.distant
    } else {
        &palette.near
    };
    pass.entity == e
        && *range == palette.range(pass.distant)
        && world
            .get::<MeshMaterial3d<IceMaterial>>(e)
            .is_some_and(|m| &m.0 == material)
}

impl IcePalette {
    pub(crate) fn bind_pass(&self, world: &mut World, entity: Entity, distant: bool) {
        let handle = if distant { &self.distant } else { &self.near };
        world.entity_mut(entity).insert((
            MeshMaterial3d(handle.clone()),
            self.range(distant),
            IcePass { entity, distant },
        ));
    }

    pub(crate) fn new(
        server: &AssetServer,
        materials: &mut Assets<IceMaterial>,
        settings: IceSettings,
        level: usize,
    ) -> Self {
        let mut make = |distant: bool| {
            materials.add(IceMaterial {
                base: StandardMaterial {
                    alpha_mode: if distant {
                        AlphaMode::AlphaToCoverage
                    } else {
                        AlphaMode::Blend
                    },
                    opaque_render_method: OpaqueRendererMethod::Forward,
                    perceptual_roughness: settings.rauheit,
                    reflectance: 0.39,
                    ..default()
                },
                extension: Ice {
                    optics: Vec4::new(
                        settings.deckkraft,
                        settings.rauheit,
                        settings.kristalle,
                        if distant { 1. } else { 0. },
                    ),
                },
            })
        };
        Self {
            settings,
            near: make(false),
            distant: make(true),
            level,
            shader: server.load(SHADER),
        }
    }
    pub(crate) fn range(&self, distant: bool) -> VisibilityRange {
        let near = self.settings.nah_m[self.level];
        let blend = near..near + self.settings.blende_m[self.level];
        // E244 removes the source and its skin together. No extra fade-out
        // inside that streamed range. Both draws have the exact same pivot.
        if distant {
            VisibilityRange {
                start_margin: blend,
                end_margin: f32::MAX..f32::MAX,
                use_aabb: false,
            }
        } else {
            VisibilityRange {
                start_margin: 0.0..0.0,
                end_margin: blend,
                use_aabb: false,
            }
        }
    }
}
