import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> optics:vec4<f32>;

// Stationary model-space facets. Screen derivatives bound the narrow veins,
// so they fade out before becoming subpixel sparkles. No time-based glitter.
fn hash(p:vec3<f32>)->f32{
    var q=fract(p*vec3<f32>(0.1031,0.11369,0.13787));
    q+=dot(q,q.yzx+19.19);
    return fract((q.x+q.y)*q.z);
}
fn cubes(p:vec3<f32>)->f32{
    let cell=floor(p);
    let r=fract(p);
    let t=r*r*(3.0-2.0*r);
    let c=vec3<f32>(1.0,0.0,0.0);
    return mix(
        mix(mix(hash(cell),hash(cell+c.xyz),t.x),mix(hash(cell+c.yxz),hash(cell+c.xxy),t.x),t.y),
        mix(mix(hash(cell+c.yzx),hash(cell+c.xyx),t.x),
            mix(hash(cell+c.yxx),hash(cell+1.0),t.x),t.y),
        t.z);
}
// Stratified 2x2 cells. Randomized diagonal order and a local jitter
// avoid the sloping bands of interleaved-gradient dithering when scaled.
fn coverage_threshold(pixel:vec2<f32>)->f32{
    let p=vec2<u32>(pixel);
    let cell=p>>vec2<u32>(1u);
    var h=cell.x*0x9e3779b9u+cell.y*0x85ebca6bu;
    h=(h^(h>>16u))*0x7feb352du;
    h=(h^(h>>15u))*0x846ca68bu;
    h=h^(h>>16u);
    let order=(((p.x^p.y)&1u)*2u+(p.y&1u))^(h&3u);
    return (f32(order)+f32((h>>8u)&255u)/256.0)*0.25;
}
@fragment
fn fragment(in:VertexOutput, @builtin(front_facing) front:bool)->FragmentOutput{
    @if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position,in.visibility_range_dither);
    // Exact same endpoint as the E281 CPU triangle picker.
    if in.color.a<=0.0001 { discard; }
    var light=pbr_input_from_standard_material(in,front);
    let p=vec3<f32>(in.uv.x,in.color.b,in.uv.y);
    let span=max(length(dpdx(p)),length(dpdy(p)));
    let coverage=clamp(in.color.a,0.0,1.0);
    let thick=clamp(in.color.r,0.0,1.0);
    let variation=clamp(in.color.g,0.0,1.0);
    let base_n=normalize(light.world_normal);
    // Steepness follows the real collapsing mesh. A uniform thaw cannot
    // paint a fake white outline over the entire object.
    let slope=fwidth(coverage)/max(span,0.00001);
    let border=smoothstep(0.4,2.1,slope);
    let edge=4.0*coverage*(1.0-coverage)*border;
    let dx=dpdx(in.world_position.xyz);
    let dy=dpdy(in.world_position.xyz);
    let geometric=cross(dy,dx);
    let live=geometric*inverseSqrt(max(1.0e-24,dot(geometric,geometric)));
    let facing_normal=select(-live,live,dot(live,base_n)>=0.0);
    let n=normalize(mix(base_n,facing_normal,0.82*edge));
    let facing=clamp(dot(n,light.V),0.0,1.0);
    let grazing=1.0-facing;
    let rim=grazing*(0.18+0.82*grazing*grazing);
    var amount=optics.x*(0.65+0.55*thick)+0.60*rim+0.19*edge;
    var reflection=0.0;
    var lip=0.0;
    var salt=0.0;
    var blue=0.0;
    var mirror=0.0;
    var frost=variation;
    light.N=n;
    let far=optics.w>0.5;
    if far {
        let threshold=coverage_threshold(in.position.xy);
        let weight=min(0.92,amount)*coverage;
        // Depth-writing sample coverage. No blend on distant objects. The
        // hardware pattern preserves subpixel detail at MSAA 2x and 4x.
        @if(ALPHA_TO_COVERAGE)
        amount=clamp(weight+(threshold-0.5)*min(0.12,weight),0.0,1.0);
        @if(!ALPHA_TO_COVERAGE)
        if threshold>weight {discard;}
        @if(!ALPHA_TO_COVERAGE)
        amount=1.0;
    } else {
        let detail=1.0-smoothstep(0.009,0.052,span);
        let vein_mask=1.0-smoothstep(0.0015,0.014,span);
        let ripple=cubes(p*3.1+vec3<f32>(7.1,2.1,0.0));
        let q=p*9.3+0.62*ripple;
        let grain=cubes(q);
        let micro=cubes(q*2.7+grain);
        // A faint double wall to a split, with the blue edge displaced
        // towards the interior. Both halves move with the original model.
        let axis=vec3<f32>(0.87,0.43,0.42);
        let a=fract(dot(p,axis)*4.7+grain*0.58+0.12*abs(2.0*micro-1.0))-0.5;
        let b=fract(dot(p,axis.zxy)*6.15+ripple*0.60+grain*0.27)-0.5;
        let width=max(0.0007,span)*3.0;
        let crack=select(a,b,abs(b)<abs(a));
        let threads=1.0-smoothstep(0.002,0.008+width,abs(crack));
        let dark=1.0-smoothstep(0.009,0.024+width,abs(crack-0.019));
        let pocket=smoothstep(0.42,0.77,grain);
        blue=vein_mask*optics.z*pocket*dark*0.84;
        let s=p*35.0;
        let id=floor(s);
        let bead=hash(id);
        let center=(fract(s)-0.5)+(vec3<f32>(bead,hash(id+8.0),hash(id-3.0))-0.5)*0.55;
        let ring=length(center);
        let glints=smoothstep(0.53,0.86,bead)*(1.0-smoothstep(0.013,0.095+span*5.0,ring));
        let flecks=smoothstep(0.77,0.942,micro)*smoothstep(0.26,0.85,grain);
        salt=optics.z*vein_mask*(threads*pocket*0.85+flecks*0.80
            +glints*(1.0-smoothstep(0.0012,0.0040,span)));
        let wet_mark=abs(coverage+0.18*(micro-0.5)-0.39);
        lip=border*(1.0-smoothstep(0.028,0.11+span*3.0,wet_mark))*(0.6+0.4*grain);
        frost=mix(variation,clamp(0.29*variation+0.53*ripple+0.26*grain
            +0.22*(micro-0.5),0.0,1.0),detail);
        let drift=vec3<f32>(ripple,grain,micro)-0.5;
        let perturb=drift-n*dot(n,drift);
        light.N=normalize(n+detail*(0.22+0.26*edge)*perturb);
        // Narrow, broken sky reflection. This is a soft lobe on the
        // relief, not a reflected view or a second light source.
        let sky_ray=reflect(-light.V,light.N);
        let line=sky_ray.y-0.21-ripple*0.29-0.10*grain;
        let glint=1.0-smoothstep(0.012,0.092,abs(line));
        let bevel=1.0-smoothstep(0.001,0.037,abs(line+0.126));
        mirror=(0.29+0.46*rim)*(glint+0.39*bevel)*(0.58+0.42*grain)*detail;
        reflection=mirror+0.22*detail*rim;
        amount=clamp(amount+salt*0.58+reflection*0.7+(frost-0.5)*0.31+lip*0.40,0.0,0.96)
            *mix(smoothstep(0.0,0.85,coverage),smoothstep(0.0,0.37,coverage),border);
    }
    let deep=vec3<f32>(0.006,0.115,0.39);
    let pool=vec3<f32>(0.11,0.56,0.92);
    let body=mix(deep,pool,clamp(frost*0.83+0.29*(1.0-thick)-blue,0.0,1.0));
    let pearl=vec3<f32>(0.57,0.92,1.0);
    let white=clamp(0.81*rim+0.14*edge+salt+reflection+lip*0.76,0.0,1.0);
    light.material.base_color=vec4<f32>(mix(body,pearl,white),amount);
    light.material.perceptual_roughness=clamp(optics.y+(frost-0.5)*0.18+0.15*salt-0.09*edge,0.08,0.65);
    var out:FragmentOutput;
    var result=apply_pbr_lighting(light);
    let cold=mix(vec3<f32>(0.64,0.89,1.11),vec3<f32>(0.95,1.0,1.0),white);
    let spec=vec3<f32>(0.83,0.96,1.0)*(0.51*mirror+0.38*lip+0.26*salt);
    result=vec4<f32>(result.rgb*cold+spec*dot(result.rgb,vec3<f32>(0.23,0.63,0.14)),result.a);
    out.color=main_pass_post_lighting_processing(light,result);
    return out;
}
