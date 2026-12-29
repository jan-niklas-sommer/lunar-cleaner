// E253 true small local refraction. Reuse E254's one current opaque HDR copy
// and depth; no separate render target or bright translucent rectangle.
import bevy_pbr::render::forward_io::{VertexOutput,FragmentOutput};
@if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER && VERTEX_UVS_A)
import bevy_pbr::{render::{mesh_view_bindings as view_bindings,
    view_transformations::{uv_to_ndc,position_ndc_to_world,position_world_to_view}},prepass::utils::prepass_depth};
@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> optics:vec4<f32>;

@if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER && VERTEX_UVS_A)
fn scene_depth(pixel:vec2<f32>,viewport:vec4<f32>)->f32 {
    if any(pixel<viewport.xy+vec2<f32>(0.5))||any(pixel>viewport.xy+viewport.zw-vec2<f32>(0.5)){return -1.0;}
    let depth=prepass_depth(vec4<f32>(pixel,0.0,1.0),0u);
    // Missing prepass/wrong binding/sky: no speculative distortion.
    if !(depth>0.0&&depth<=1.0){return -1.0;}
    let uv=(pixel-viewport.xy)/viewport.zw;
    let world=position_ndc_to_world(vec3<f32>(uv_to_ndc(uv),depth));
    let distance=-position_world_to_view(world).z;
    if !(distance>0.0&&distance<100000.0){return -1.0;}
    return distance;
}
@fragment
fn fragment(in:VertexOutput,@builtin(front_facing) front:bool)->FragmentOutput {
    var out:FragmentOutput;out.color=vec4<f32>(0.0);
    @if(VIEW_TRANSMISSION_TEXTURE && DEPTH_PREPASS && !MULTISAMPLED && !WEBGL2 && !TONEMAP_IN_SHADER && VERTEX_UVS_A) {
        if !front||!(optics.x>0.015&&optics.x<=1.0){return out;}
        let uv=in.uv;let ellipse=vec2<f32>(2.0*uv.x-1.0,2.0*uv.y-1.0);
        let mask=(1.0-smoothstep(0.10,1.0,dot(ellipse,ellipse)));
        if !(mask>0.002){return out;}
        let viewport=view_bindings::view.viewport;
        let full_size=vec2<f32>(textureDimensions(view_bindings::view_transmission_texture));
        let depth_size=vec2<f32>(textureDimensions(view_bindings::depth_prepass_texture));
        if any(viewport.zw<vec2<f32>(16.0))||any(full_size<viewport.xy+viewport.zw)||any(depth_size<viewport.xy+viewport.zw){return out;}
        // Current card depth in genuine view metres. Only sufficiently behind
        // opaque receivers may be sampled, and neighbouring depth must agree
        // so the shift never drags a nearer silhouette across the receiver.
        let card_depth=-position_world_to_view(in.world_position.xyz).z;
        if !(card_depth>0.10&&card_depth<=4.1){return out;}
        let pixel=floor(in.position.xy)+vec2<f32>(0.5);
        let base=scene_depth(pixel,viewport);
        if !(base>card_depth+0.07){return out;}
        let phase=optics.y;
        // Smooth continuous periodic hot-air ripples, at most ~2 pixels.
        // Fade to zero at the physical card edge. No flashing or additive tint.
        let wave=vec2<f32>(sin(uv.y*17.0-phase)*0.72+sin(uv.y*31.0-phase*2.0+uv.x*5.0)*0.28,
            sin(uv.x*19.0+uv.y*8.0-phase*2.0)*0.38);
        let shift=pixel+2.15*wave*mask*optics.x;
        if any(abs(shift-pixel)>vec2<f32>(2.2)){return out;}
        let origin=floor(shift-vec2<f32>(0.5))+vec2<f32>(0.5);
        var confidence=1.0;
        let threshold=0.16+0.014*min(base,20.0);
        // Check all four bilinear footprint taps of the shifted HDR sample.
        for(var i=0u;i<4u;i+=1u){
            let tap=origin+vec2<f32>(f32(i&1u),f32(i>>1u));
            let depth=scene_depth(tap,viewport);
            if !(depth>card_depth+0.07){return out;}
            confidence=min(confidence,1.0-smoothstep(threshold*0.45,threshold,abs(depth-base)));
        }
        if !(confidence>0.005){return out;}
        let colour=textureSampleLevel(view_bindings::view_transmission_texture,view_bindings::view_transmission_sampler,shift/full_size,0.0).rgb;
        if !all(abs(colour)<vec3<f32>(100000.0)){return out;}
        out.color=vec4<f32>(max(colour,vec3<f32>(0.0)),clamp(mask*mask*confidence*optics.x*0.55,0.0,0.55));
    }
    return out;
}
