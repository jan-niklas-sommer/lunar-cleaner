import bevy_pbr::render::{
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    forward_io::{VertexOutput, FragmentOutput},
};
import bevy_pbr::decal::clustered::apply_decals;
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

import package::forest_preview::ground_brush::{Cover, footprint, pigment, dry_grain, colour, relief};
import package::forest_preview::global_melt_wetness::melt_wet_optics;

@group(constants::MATERIAL_BIND_GROUP) @binding(102) var habitat: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var lookup: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> chart: mat3x3<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var<uniform> lake_radius: f32;
@group(constants::MATERIAL_BIND_GROUP) @binding(108) var<uniform> water_bed: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(109) var<uniform> wet_sky_horizon: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(110) var<uniform> wet_sky_zenith: vec4<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(111) var biome_palette: texture_cube<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(112) var biome_lookup: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(113) var<uniform> biome_enabled: f32;
@group(constants::MATERIAL_BIND_GROUP) @binding(114) var partner_habitat: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(115) var partner_lookup: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(116) var<uniform> partner_chart: mat3x3<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(117) var<uniform> partner_chart_enabled: f32;

// These axes rotate the large colour masses away from both the cube
// tessellation and the three projections of the small painted marks.
fn field(p: vec3<f32>) -> f32 {
    let a = sin(p + sin(p.zxy*1.67 + p.yzx*0.52));
    return 0.5 + dot(a,vec3<f32>(0.225,0.158,0.117));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var surface = in;
    surface.color = vec4<f32>(1.0);
    var input = pbr_input_from_standard_material(surface, is_front);
    let p = vec3<f32>(in.uv, in.uv_b.x);
    // Immutable terrain-painted cube; smooth directional sampling, shared by
    // every LOD. Legacy worlds leave the old pigment and grain path intact.
    var climate = vec4<f32>(0.0);
    if biome_enabled>0.5 {
        climate=textureSampleLevel(biome_palette,biome_lookup,normalize(p),0.0);
    }
    let q = chart * p;
    let offset = q.xy/max(1.0,q.z);
    let habitat_fade = 1.0-smoothstep(0.35,0.48,max(abs(offset.x),abs(offset.y)));
    var anchor = textureSampleLevel(habitat,lookup,offset+vec2<f32>(0.5),0.0)*habitat_fade;
    if partner_chart_enabled>0.5 {
        // A projected chart is valid only on its own hemisphere. Never
        // mirror an island of vegetation on the antipode. Maxima combine
        // overlap without double-darkening stable shared world anchors.
        if q.z<=0.0 { anchor=vec4<f32>(0.0); }
        let peer=partner_chart*p;
        if peer.z>0.0 {
            let peer_offset=peer.xy/max(1.0,peer.z);
            let peer_fade=1.0-smoothstep(0.35,0.48,max(abs(peer_offset.x),abs(peer_offset.y)));
            let peer_anchor=textureSampleLevel(partner_habitat,partner_lookup,peer_offset+vec2<f32>(0.5),0.0)*peer_fade;
            anchor=max(anchor,peer_anchor);
        }
    }

    let t = vec3<f32>(dot(p,vec3<f32>(0.61,-0.74,0.28)),
        dot(p,vec3<f32>(0.76,0.40,-0.53)),dot(p,vec3<f32>(0.29,0.54,0.79)));
    // Keep procedural colour flecks from aliasing beyond their pixel footprint.
    // The projected span is in metres per pixel, independent of resolution.
    let span = max(length(dpdx(t)),length(dpdy(t)));
    let detail = 1.0-smoothstep(0.13,0.40,span);
    let fine = 1.0-smoothstep(0.05,0.18,span);
    let broad = mix(0.5,field(t*0.217),1.0-smoothstep(1.7,6.0,span));
    let mid = 1.0-smoothstep(0.38,1.9,span);
    let clumps = mix(0.5,field(t*0.96 + 1.74*broad),mid);
    let tussock = mix(0.5,field(t*4.67 + 2.1*clumps),detail);
    let fleck = mix(0.5,field(t*12.23),fine);
    let moisture = mix(0.5,field(t.zyx*0.47+2.7),1.0-smoothstep(0.84,3.8,span));
    let moss = max(smoothstep(0.06,0.66,anchor.g),smoothstep(0.40,0.81,moisture)*0.78);
    let leaves = max(smoothstep(0.01,0.68,anchor.r),smoothstep(0.61,0.86,clumps)*0.46)*(1.0-0.64*moss);
    let rock = smoothstep(0.05,0.27,-1.0-in.uv_b.y);
    let edge = 0.20+(clumps-0.5)*0.22+(tussock-0.5)*0.19+(fleck-0.5)*0.085;
    let road = smoothstep(0.008,max(0.19,edge*1.95),in.uv_b.y);
    let tracks = 1.0-smoothstep(0.041,0.20,abs(in.uv_b.y-0.46+0.08*(clumps-0.5)));
    let ridge = smoothstep(0.72,0.95,in.uv_b.y)*smoothstep(0.39,0.76,clumps);
    let gravel = 0.14+0.48*smoothstep(0.36,0.81,tussock);
    let clay = smoothstep(0.18,0.72,broad*0.65+clumps*0.35);

    // Keep an irregular bank even across large distant triangles. Redistribute
    // sediment at reed roots, without moving the clipped lake surface.
    let depth = lake_radius-length(p);
    let coverage = dot(in.color,vec4<f32>(1.0));
    // On large triangles linear interpolation can import dry grass from
    // a corner several metres inland. Below water keep the interpolated
    // mineral proportions but restore coverage from the radial depth.
    let fringe = max(coverage,smoothstep(-0.02,0.075,depth));
    let sediment = in.color * (fringe/max(0.00001,coverage));
    let bank = mix(sediment,vec4<f32>(0.04,0.04,0.26,0.66)*fringe,anchor.a*0.84)
        * (1.0+(tussock-0.5)*(1.0-fringe)*1.12);
    let land = max(0.0,1.0-dot(bank,vec4<f32>(1.0)));
    let dry = land*(1.0-rock);
    let grass = dry*(1.0-road);
    let plants = vec3<f32>((1.0-leaves)*(1.0-moss),leaves,(1.0-leaves)*moss);
    let dirt = vec3<f32>((1.0-gravel)*(1.0-clay),(1.0-gravel)*clay,gravel);
    // Only the desert share of actual dry off-road land trades grass marks
    // for the original mineral/dirt brush library. Sediment (bank), road
    // grain, rock coverage, alpha and geometry use the untouched contract.
    var plant_cover=plants*grass;
    var dirt_cover=dirt*(dry*road);
    if biome_enabled>0.5 {
        let arid=climate.a;
        plant_cover*=1.0-arid;
        dirt_cover+=vec3<f32>(0.19,0.64,0.17)*(grass*arid);
    }
    let w = Cover(plant_cover,dirt_cover,land*rock,bank);

    // Derivatives stay outside divergent sampling. Smooth directional weights
    // are independent of chunk identity, camera up and the pole convention.
    let a = footprint(p.yz);
    let b = footprint(p.zx);
    let c = footprint(p.xy);
    let bias = smoothstep(vec3<f32>(0.37),vec3<f32>(0.9),abs(normalize(p)));
    let power = bias*bias*bias*bias;
    // Redistribute sub-UNORM contributions continuously before sampling.
    // Even near a cube corner the strongest axis still has >= 1/3 weight.
    let raw = power*power / dot(power,power);
    let cut = max(vec3<f32>(0.0), raw-vec3<f32>(1.0/255.0));
    let axis = cut / dot(cut,vec3<f32>(1.0));
    let view = axis*detail;
    let sample = pigment(a,w,view.x) + pigment(b,w,view.y) + pigment(c,w,view.z)
        + dry_grain(a,span,axis.x*dry) + dry_grain(b,span,axis.y*dry) + dry_grain(c,span,axis.z*dry)
        + vec4<f32>(0.502,0.502,0.502,0.83)*(1.0-detail);
    // Compensate for variance lost by blending several independent projections.
    let contrast = 1.17 * inverseSqrt(dot(axis,axis));
    let paint = vec4<f32>(vec3<f32>(0.502)+(sample.rgb-vec3<f32>(0.502))*contrast,sample.a);
    let meadow = mix(vec3<f32>(0.058,0.125,0.031),vec3<f32>(0.257,0.388,0.083),
        smoothstep(0.17,0.89,broad*0.46+clumps*0.35+tussock*0.19));
    let green = mix(meadow,vec3<f32>(0.053,0.124,0.034),moss);
    let humus = mix(green,vec3<f32>(0.195,0.112,0.042),leaves);
    let ochre = mix(vec3<f32>(0.232,0.114,0.04),vec3<f32>(0.485,0.288,0.113),
        0.63*broad+0.37*clumps);
    let packed = mix(ochre,vec3<f32>(0.155,0.089,0.035),tracks*(0.37+0.25*moisture));
    let stones = smoothstep(0.72,0.94,fleck)*smoothstep(0.48,0.87,tussock)*0.36;
    let trail = mix(mix(packed,vec3<f32>(0.67,0.52,0.31),stones*0.57),green,ridge*0.46);
    var ground = mix(humus,trail,road)*(0.88+0.24*fleck);
    var rock_colour=vec3<f32>(0.28,0.25,0.19);
    if biome_enabled>0.5 {
        // Shared Cozy detail and original contact relief, coloured by the
        // continuous biome mixture. Warm sandstone on actual rocky arid
        // ground, muted/living tints elsewhere; never claim new geology.
        let climate_variation=0.56+0.58*broad+0.22*clumps;
        let climate_ground=climate.rgb*climate_variation;
        let living=mix(humus,climate_ground,0.55+0.44*climate.a);
        ground=mix(living,trail,road)*(0.88+0.24*fleck);
        rock_colour=mix(rock_colour,climate.rgb*(0.74+0.34*broad),0.24+0.66*climate.a);
    }
    let base = mix(ground,rock_colour,rock)*land
        + vec3<f32>(0.258,0.234,0.207)*bank.x + vec3<f32>(0.53,0.38,0.20)*bank.y
        + vec3<f32>(0.074,0.050,0.039)*bank.z + vec3<f32>(0.105,0.085,0.032)*bank.w;
    // Static silt, minerals and organic deposits follow the actual bed.
    // No water surface displacement, extra shoreline or gameplay wetness.
    let margin = min(1.0,fringe*1.6);
    let silt = margin*(1.0-smoothstep(0.012,0.19,abs(depth+0.035*clumps)));
    let shallow = margin*smoothstep(-0.02,0.17,depth);
    let bed = mix(base,base*vec3<f32>(0.50,0.73,0.79),shallow);
    // Use the contact mask on sediment too, including the roots of reeds.
    let contact = smoothstep(0.003,0.60,anchor.b);
    let shore = bed * (1.0-(0.22+0.19*tussock)*silt-0.18*anchor.a*margin)
        * (1.0-0.40*contact);
    // Stylized soft caustic ribbons in actual shallow submerged sediment.
    // Body-space phase is the same as the existing water surface, with
    // integral harmonics for a smooth wrap. No emissive or fake water plane.
    var shallow_pigment = shore;
    let bed_weight = smoothstep(0.025,0.12,depth)*(1.0-smoothstep(0.48,1.45,depth))
        *(1.0-smoothstep(0.11,0.35,span))*margin*(1.0-0.60*contact)*water_bed.y;
    if bed_weight>0.0 {
        let phase = water_bed.x;
        let u = sin(dot(p,vec3<f32>(2.7,1.5,-1.9))+phase);
        let v = sin(dot(p,vec3<f32>(-1.6,2.1,2.9))-phase*2.0);
        let warp = sin(dot(p,vec3<f32>(1.2,-2.8,1.0))+phase);
        let ribbon = 1.0-smoothstep(0.04,0.26,abs(u+v*0.68+warp*0.32));
        shallow_pigment = shore*(1.0+bed_weight*(ribbon-0.22));
    }
    let dry_paint = colour(shallow_pigment,paint);
    // Restrained local moisture darkens the existing pigment, and the same
    // scene lighting produces its wet highlights. No water-plane/material
    // substitution, no change whatever when the visual cache is dry.
    // Native WaterBedRead strength is exactly 0.24 High, 0.14 Medium, 0 Low;
    // use that existing actual applied quality, never a second graphics owner.
    let wet_detail=water_bed.y>=0.23;
    var px=vec3<f32>(0.0);var py=vec3<f32>(0.0);
    if wet_detail {
        // Actual streamed Earth body-space geometry, before any nonuniform
        // wet-mask branch. Its local geometric slope, not a random flow ray.
        px=dpdx(p);py=dpdy(p);
    }
    let wet_read=melt_wet_optics(p,span,wet_detail);
    let wet = wet_read.wet*(1.0-smoothstep(-0.04,0.03,depth));
    input.material.base_color = dry_paint;
    input.material.perceptual_roughness = paint.a;
    if wet>0.0 {
        input.material.base_color = vec4<f32>(mix(dry_paint.rgb,dry_paint.rgb*vec3<f32>(0.66,0.70,0.72),wet),dry_paint.a);
        input.material.perceptual_roughness = mix(paint.a,min(paint.a,0.43),wet);
        if wet_detail && depth< -0.025 {
            let exposed=1.0-smoothstep(-0.15,-0.025,depth);
            let rim=wet_read.inside_rim*exposed;
            var ribbon=0.0;
            let resolved=1.0-smoothstep(0.008,0.040,span);
            let cross_n=cross(px,py);
            if resolved>0.0 && dot(cross_n,cross_n)>1e-16 && length(p)>1.0 {
                let radial=normalize(p);var n=normalize(cross_n);
                if dot(n,radial)<0.0{n=-n;}
                let down=n*dot(n,radial)-radial;
                let slope=length(down);
                if slope>0.025 && slope<=1.0001 {
                    let d=down/slope;
                    // Body-space filtering along this *real* local downhill
                    // tangent lengthens wet brush streaks, without rotating
                    // absolute UVs every LOD or inventing a fluid trajectory.
                    let dt=vec3<f32>(dot(d,vec3<f32>(0.61,-0.74,0.28)),
                        dot(d,vec3<f32>(0.76,0.40,-0.53)),dot(d,vec3<f32>(0.29,0.54,0.79)));
                    let u=t*17.0;let step=dt*(0.055*17.0);
                    let grain=field(u)*0.46+(field(u-step)+field(u+step))*0.27;
                    let line=1.0-smoothstep(0.035,0.15,abs(grain-0.54));
                    ribbon=wet*exposed*resolved*smoothstep(0.025,0.32,slope)*line;
                }
            }
            // Subtle inner melt edge and narrow wet streak optics only on
            // already confirmed wet, actually exposed Earth. No new area,
            // water film geometry, emissive glints, clock or flow simulation.
            let wet_colour=input.material.base_color;
            input.material.base_color=vec4<f32>(wet_colour.rgb*(1.0-0.025*rim-0.018*ribbon),wet_colour.a);
            let rough=input.material.perceptual_roughness;
            input.material.perceptual_roughness=max(min(0.34,rough),rough-0.045*rim-0.035*ribbon);
        }
    }
    input.N = relief(in.world_position.xyz,input.N,paint.b);
    apply_decals(&input);
    var lit = apply_pbr_lighting(input);
    // Exact current existing E252 sky palette only in the explicit native
    // High experiment; stable, cheap fallback without the screen copy.
    // No change on dry/submerged ground or the original Low/Medium/default.
    if wet_sky_horizon.w>0.5 && wet>0.0 {
        let dry_wet=wet*(1.0-smoothstep(-0.15,-0.025,depth));
        if dry_wet>0.0 {
            let v=normalize(input.V);
            let reflected=reflect(-v,input.N);
            let sky_up=clamp(dot(reflected,normalize(in.world_normal)),0.0,1.0);
            let sky=mix(wet_sky_horizon.rgb,wet_sky_zenith.rgb,smoothstep(0.05,0.85,sky_up));
            let fresnel=0.04+0.96*pow(1.0-clamp(dot(input.N,v),0.0,1.0),5.0);
            let amount=dry_wet*dry_wet*(0.035+0.10*fresnel);
            lit=vec4<f32>(mix(lit.rgb,sky,amount),lit.a);
        }
    }
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(input,lit);
    // Exact same stock complementary mask as the already existing opaque
    // snow shader / PBR prepass; after all derivative-based ground pigment.
    // No change on the default pipeline without a VisibilityRange.
    @if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position,in.visibility_range_dither);
    return out;
}
