@group(constants::MATERIAL_BIND_GROUP) @binding(100) var strokes: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var filtering: sampler;

// Two differently oriented fields. Smooth phase drift breaks long rows
// without discontinuities at tile boundaries or changes with the camera.
struct Footprint {
    a: vec2<f32>,
    b: vec2<f32>,
    ax: vec2<f32>,
    ay: vec2<f32>,
    bx: vec2<f32>,
    by: vec2<f32>,
    blend: f32,
}

// Explicit gradients are calculated before divergent control flow. Thus even a
// single pixel of a bank or a path keeps the same mip as the adjacent terrain.
fn brush(f: Footprint, layer: i32, weight: f32) -> vec4<f32> {
    if weight <= 0.0 { return vec4<f32>(0.0); }
    // Moss tips form smaller tufts than the surrounding blades and litter.
    // Scale both gradients with the strokes, including at a grazing angle.
    let scale = select(1.0,1.42,layer == 2);
    let a = textureSampleGrad(strokes, filtering, f.a*scale, layer, f.ax*scale, f.ay*scale);
    let b = textureSampleGrad(strokes, filtering, f.b*scale, layer, f.bx*scale, f.by*scale);
    return weight * mix(a,b,f.blend);
}

// Fine broken strokes for the crouched, close inspection of a breath mark.
// The soil layer has small irregular swipes and seed-sized stones. Reuse it
// without enlarging the gravel or changing the material's mean value.
fn dry_grain(f: Footprint, span: f32, exposed: f32) -> vec4<f32> {
    let amount = exposed * (1.0-smoothstep(0.0011,0.0031,span));
    if amount <= 0.0 { return vec4<f32>(0.0); }
    let a = textureSampleGrad(strokes, filtering, f.a*6.37, 3, f.ax*6.37, f.ay*6.37);
    let b = textureSampleGrad(strokes, filtering, f.b*8.15, 3, f.bx*8.15, f.by*8.15);
    return (mix(a,b,f.blend)-vec4<f32>(0.502,0.502,0.502,0.875))
        * vec4<f32>(0.71,0.48,0.15,0.32)*amount;
}

// Shared painterly layers. The dry and wet palettes give the values their
// local colour, while all four texture channels remain linear.
struct Cover {
    plants: vec3<f32>,
    path: vec3<f32>,
    stone: f32,
    bank: vec4<f32>,
}

fn pigment(f: Footprint, w: Cover, factor: f32) -> vec4<f32> {
    if factor <= 0.0 { return vec4<f32>(0.0); }
    return factor * (brush(f,0,w.plants.x) + brush(f,1,w.plants.y)
        + brush(f,2,w.plants.z) + brush(f,3,w.path.x) + brush(f,4,w.path.y)
        + brush(f,5,w.path.z+w.bank.x) + brush(f,6,w.stone)
        + brush(f,7,w.bank.y) + brush(f,8,w.bank.z) + brush(f,9,w.bank.w));
}

fn footprint(p: vec2<f32>) -> Footprint {
    let uv = p/3.0 + 0.075*sin(p.yx*1.47+sin(p*0.91));
    let second = vec2<f32>(uv.x*0.69-uv.y*0.87, uv.x*0.87+uv.y*0.69);
    return Footprint(uv,second,dpdx(uv),dpdy(uv),dpdx(second),dpdy(second),
        0.5+0.38*sin(uv.x*1.7+sin(uv.y*2.9)));
}

fn colour(base: vec3<f32>, paint: vec4<f32>) -> vec4<f32> {
    let tone = (paint.g*1.992-1.0)*vec3<f32>(0.85,0.03,-0.76);
    let ao = 1.0-min(0.13,max(0.0,0.5-paint.b)*0.45);
    return vec4<f32>(base*(clamp(1.0+(paint.r*1.992-1.0)*2.65,0.39,1.8)+tone)*ao,1.0);
}

// A surface gradient built from the same mip-filtered height as albedo.
fn relief(world: vec3<f32>, n: vec3<f32>, height: f32) -> vec3<f32> {
    let dx = dpdx(world);
    let dy = dpdy(world);
    let u = cross(dy,n);
    let v = cross(n,dx);
    let det = dot(dx,u);
    let grad = dpdx(height)*u + dpdy(height)*v;
    // det has units of square metres per pixel. A fixed 1e-5 floor erased
    // nearly all relief when the tool was within a few centimetres of snow.
    let slope = sign(det)*0.005*grad/max(abs(det),0.000000001);
    return normalize(n - slope*min(1.0,0.19*inverseSqrt(max(0.000001,dot(slope,slope)))));
}
