//! Two shared material instances. The Lava Gun writes depth, while the
//! original premultiplied material keeps soft edges for the other tools.
use bevy::{prelude::*, render::render_resource::AsBindGroup, shader::ShaderRef};

#[derive(Asset, Debug, TypePath, AsBindGroup, Clone)]
pub(super) struct Paint {
    #[uniform(0)]
    pub(super) tone: Vec4,
    #[uniform(1)]
    pub(super) liquid: u32,
}

impl Material for Paint {
    fn fragment_shader() -> ShaderRef {
        "tool_vfx/paint.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        if self.liquid != 0 {
            AlphaMode::Opaque
        } else {
            AlphaMode::Premultiplied
        }
    }
    fn enable_shadows() -> bool {
        false
    }
    fn enable_prepass() -> bool {
        false
    }
}
