//! One translucent material for all surface meshes. Vertex colours carry
//! the authored gradients. No sprite atlas, projected quads or shadow passes.
use bevy::{prelude::*, render::render_resource::AsBindGroup, shader::ShaderRef};

#[derive(Asset, Debug, TypePath, AsBindGroup, Clone)]
pub(super) struct Paint {
    #[uniform(0)]
    pub(super) tone: Vec4,
}

impl Material for Paint {
    fn fragment_shader() -> ShaderRef {
        "tool_vfx/paint.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    fn enable_shadows() -> bool {
        false
    }
    fn enable_prepass() -> bool {
        false
    }
}
