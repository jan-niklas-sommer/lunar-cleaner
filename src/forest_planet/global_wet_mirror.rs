//! Optional E254 colour-only pass over the exact existing opaque Earth mesh.
//! This source type owns no camera, entity, texture allocation or gameplay.
//! A later native owner may install at most four verified current mesh draws.
use super::Ground;
use bevy::{
    mesh::MeshVertexBufferLayoutRef,
    pbr::{Material,MaterialPipeline,MaterialPipelineKey},
    prelude::*,
    render::render_resource::{AsBindGroup,ColorWrites,CompareFunction,Face,
        RenderPipelineDescriptor,SpecializedMeshPipelineError},
    shader::ShaderRef,
};

#[derive(Asset,TypePath,AsBindGroup,Clone,Debug)]
pub(crate) struct WetMirror {
    #[uniform(105)]
    lake_radius:f32,
    #[texture(106)]
    #[sampler(107)]
    wetness:Handle<Image>,
}
impl WetMirror {
    /// Borrow the actual Ground's atlas, never create or advance a second mask.
    /// No valid lake/chart radius means no visual candidate.
    pub(crate) fn from_ground(ground:&Ground)->Option<Self> {
        let lake_radius=ground.extension.lake_radius;
        if !lake_radius.is_finite()||lake_radius<=0.0 {return None;}
        Some(Self{lake_radius,wetness:ground.extension.wetness.clone()})
    }
    pub(crate) fn matches_ground(&self,ground:&Ground)->bool {
        self.lake_radius.to_bits()==ground.extension.lake_radius.to_bits()
            &&self.wetness.id()==ground.extension.wetness.id()
    }
}
impl Material for WetMirror {
    fn fragment_shader()->ShaderRef {"forest_preview/global_wet_mirror.wesl".into()}
    fn alpha_mode(&self)->AlphaMode {AlphaMode::Blend}
    // Bevy 0.20.1 supplies its one existing opaque HDR transmission copy.
    // No StandardMaterial refraction, no separate screen target.
    fn reads_view_transmission_texture(&self)->bool {true}
    fn enable_prepass()->bool {false}
    fn enable_shadows()->bool {false}
    fn enable_oit()->bool {false}
    fn specialize(
        _pipeline:&MaterialPipeline,descriptor:&mut RenderPipelineDescriptor,
        _layout:&MeshVertexBufferLayoutRef,_key:MaterialPipelineKey<Self>,
    )->Result<(),SpecializedMeshPipelineError> {
        // Exact same default mesh vertex transform and front-face winding as
        // opaque Ground. No bias or extra shell. Existing nearer snow, paths,
        // solid buildings or other opaque objects reject this optical pass.
        descriptor.primitive.cull_mode=Some(Face::Back);
        if let Some(depth)=descriptor.depth_stencil.as_mut() {
            depth.depth_compare=Some(CompareFunction::Equal);
            depth.depth_write_enabled=Some(false);
        } else if let Some(fragment)=descriptor.fragment.as_mut() {
            // Unexpected non-3D pipeline: fail closed instead of painting a
            // colour without the exact existing surface depth.
            for target in fragment.targets.iter_mut().flatten() {
                target.write_mask=ColorWrites::empty();
            }
        }
        Ok(())
    }
}
