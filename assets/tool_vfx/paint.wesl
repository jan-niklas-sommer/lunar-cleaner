// A single instanced, depth-tested paint sheet. Interpolate the drawing in
// screen space while the hardware interpolates the actual world-space depth.
import bevy_pbr::render::{
    forward_io::{Vertex, decompress_vertex},
    mesh_functions::{get_world_from_local, get_tag},
    view_transformations::position_world_to_clip,
};

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var paint: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(1) var brush: sampler;

struct Stroke {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(linear) uv: vec2<f32>,
    @location(1) @interpolate(flat) tag: u32,
};

@vertex
fn vertex(input: Vertex) -> Stroke {
    let v = decompress_vertex(input, input.instance_index);
    let frame = get_world_from_local(input.instance_index);
    let tag = get_tag(input.instance_index);
    // Keep the near edge in proportion when looking down a long flame.
    let taper = f32(tag >> 24u) / 255.0;
    let local = vec4<f32>(v.position.x, v.position.y*mix(taper, 1.0, v.uv.x), 0.0, 1.0);
    var out: Stroke;
    out.clip = position_world_to_clip((frame * local).xyz);
    out.uv = v.uv;
    out.tag = tag;
    return out;
}

@fragment
fn fragment(in: Stroke) -> @location(0) vec4<f32> {
    let layer = in.tag & 255u;
    let next = select(layer + 1u, layer - 11u, layer % 12u == 11u);
    let weight = f32((in.tag >> 8u) & 255u) / 255.0;
    let opacity = f32((in.tag >> 16u) & 255u) / 255.0;
    let a = textureSample(paint, brush, in.uv, i32(layer));
    let b = textureSample(paint, brush, in.uv, i32(next));
    // Both samples are premultiplied in linear light. Never add emission
    // through a transparent texel or across the boundary between two tools.
    return mix(a, b, weight) * opacity;
}
