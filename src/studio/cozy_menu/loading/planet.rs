//! One prelit mesh, isolated from the world, sunlight and split-screen cameras.
use super::{Back, CopyLine, FieldState, LoadingArt, LoadingScreen, Meter, Phase, Sheet, pos};
use bevy::{
    asset::RenderAssetUsages,
    camera::{RenderTarget, visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,
    ecs::system::SystemParam,
    gltf::GltfAssetLabel,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
    ui::widget::NodeImageMode,
};

// One immutable, linearly sampled atlas for all real progress states. At most
// one UI source rectangle changes per frame; the texture is never rewritten.
const RING_SIZE: usize = 448;
const STEPS_PER_GATE: usize = 6;
const RING_STEPS: usize = 6 * STEPS_PER_GATE;
const ATLAS_COLUMNS: usize = 7;
const ATLAS_WIDTH: usize = ATLAS_COLUMNS * RING_SIZE;
const ATLAS_HEIGHT: usize = (RING_STEPS + 1).div_ceil(ATLAS_COLUMNS) * RING_SIZE;
const RING_RADIUS: f32 = 207.;
const RING_HALF_WIDTH: f32 = 13.;
// The sheet is only an invisible responsive coordinate system in this mode.
const GLOBE_SIZE: f32 = 440.;
const RING_UI_SIZE: f32 = 494.;
const CENTER_X: f32 = 300.;
const CENTER_Y: f32 = 290.;
const CREAM: Color = Color::srgb_u8(0xff, 0xf1, 0xd6);
const PALE: Color = Color::srgb_u8(0xbc, 0xd9, 0xd8);
const BUTTON_FILL: Color = Color::srgb_u8(0x20, 0x48, 0x50);
const BUTTON_EDGE: Color = Color::srgb_u8(0x60, 0x85, 0x86);
const RING_SLEW: f32 = 42.; // presentation frames/second, never load authority
const ICE: [f32; 3] = [44., 104., 144.];
const TRACK: [f32; 3] = [44., 76., 83.];

#[derive(Component, Default)]
pub(super) struct ProgressRing {
    epoch: Option<u64>,
    position: f32,
}

impl ProgressRing {
    fn advance(&mut self, epoch: Option<u64>, gates: usize, quiet: bool, dt: f32) -> usize {
        let target = gates.min(6) * STEPS_PER_GATE;
        if self.epoch != epoch {
            self.epoch = epoch;
            self.position = 0.;
        }
        if epoch.is_none() {
            self.position = 0.;
        } else if quiet || target == RING_STEPS || self.position > target as f32 {
            // A rollback is immediate. The full confirmed gate set is also
            // immediate, so the closed ring is visible before reveal/fade.
            self.position = target as f32;
        } else if dt.is_finite() {
            self.position = (self.position + dt.clamp(0., 0.05) * RING_SLEW).min(target as f32);
        }
        (self.position.floor() as usize).min(target)
    }
}

fn ring_frame(step: usize) -> Rect {
    let step = step.min(RING_STEPS);
    let x = (step % ATLAS_COLUMNS * RING_SIZE) as f32;
    let y = (step / ATLAS_COLUMNS * RING_SIZE) as f32;
    Rect::new(x, y, x + RING_SIZE as f32, y + RING_SIZE as f32)
}

fn mix_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn stroke_rgb(turn: f32) -> [f32; 3] {
    // The true clockwise chronology starts in winter, passes spring at the
    // bottom, then turns through autumn into a warm final arc at 12 o'clock.
    const STOPS: [(f32, [f32; 3]); 7] = [
        (0., ICE),
        (0.20, [88., 159., 181.]),
        (0.38, [67., 141., 100.]),
        (0.56, [112., 165., 87.]),
        (0.76, [162., 112., 68.]),
        (0.93, [205., 76., 45.]),
        (1., [238., 140., 50.]),
    ];
    for pair in STOPS.windows(2) {
        let [(a, low), (b, high)] = [pair[0], pair[1]];
        if turn <= b {
            return mix_rgb(low, high, smooth((turn - a) / (b - a)));
        }
    }
    STOPS[6].1
}

const ARC_START: f32 = 15. * std::f32::consts::PI / 180.;
const ARC_SWEEP: f32 = 330. * std::f32::consts::PI / 180.;

// The cap centers are inset from the requested angular bounds so the rounded
// stroke itself, rather than its center line, defines the exact 15°/345° gap.
fn arc_center_distance(angle: f32, radius: f32, portion: f32) -> f32 {
    if portion <= 0. {
        return f32::INFINITY;
    }
    let end = ARC_START + ARC_SWEEP * portion.min(1.);
    let inset = (RING_HALF_WIDTH / RING_RADIUS).asin();
    let lo = ARC_START + inset;
    let hi = end - inset;
    if hi < lo {
        return f32::INFINITY;
    } // first visible discrete step is wider than two caps
    let distance = if (lo..=hi).contains(&angle) {
        (radius - RING_RADIUS).abs()
    } else {
        let d = |at: f32| {
            let delta = angle - at;
            ((radius - RING_RADIUS).powi(2)
                + 4. * radius * RING_RADIUS * (delta * 0.5).sin().powi(2))
            .sqrt()
        };
        d(lo).min(d(hi))
    };
    distance
}

fn arc_coverage(angle: f32, radius: f32, portion: f32) -> f32 {
    (RING_HALF_WIDTH - arc_center_distance(angle, radius, portion) + 0.5).clamp(0., 1.)
}

#[derive(Clone, Copy)]
struct RingSample {
    angle: f32,
    radius: f32,
    shade: f32,
}

impl RingSample {
    fn at(x: usize, y: usize) -> Option<Self> {
        let dx = x as f32 + 0.5 - RING_SIZE as f32 * 0.5;
        let dy = y as f32 + 0.5 - RING_SIZE as f32 * 0.5;
        let radius = dx.hypot(dy);
        let distance = (radius - RING_RADIUS).abs();
        // Leave transparent color bleed around the antialias fringe for
        // straight-alpha linear sampling at fractional UI scales.
        if distance > RING_HALF_WIDTH + 1.5 {
            return None;
        }
        let rim = smooth((distance / RING_HALF_WIDTH - 0.58) / 0.42);
        let angle = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU);
        Some(Self {
            angle,
            radius,
            shade: 1. - 0.22 * rim,
        })
    }

    fn rgba(self, step: usize) -> [u8; 4] {
        let track = arc_coverage(self.angle, self.radius, 1.);
        let fill = arc_coverage(
            self.angle,
            self.radius,
            step.min(RING_STEPS) as f32 / RING_STEPS as f32,
        );
        let coverage = if track > 0. {
            (fill / track).clamp(0., 1.)
        } else {
            0.
        };
        let season = stroke_rgb(((self.angle - ARC_START) / ARC_SWEEP).clamp(0., 1.));
        let rgb = mix_rgb(TRACK, season, coverage);
        [
            (rgb[0] * self.shade).round() as u8,
            (rgb[1] * self.shade).round() as u8,
            (rgb[2] * self.shade).round() as u8,
            (255. * track).round() as u8,
        ]
    }
}

fn ring_atlas_pixels() -> Vec<u8> {
    let mut pixels = vec![0; ATLAS_WIDTH * ATLAS_HEIGHT * 4];
    for y in 0..RING_SIZE {
        for x in 0..RING_SIZE {
            let Some(sample) = RingSample::at(x, y) else {
                continue;
            };
            for step in 0..=RING_STEPS {
                let xx = step % ATLAS_COLUMNS * RING_SIZE + x;
                let yy = step / ATLAS_COLUMNS * RING_SIZE + y;
                let offset = (yy * ATLAS_WIDTH + xx) * 4;
                pixels[offset..offset + 4].copy_from_slice(&sample.rgba(step));
            }
        }
    }
    pixels
}

fn ring_atlas() -> Image {
    let mut atlas = Image::new(
        Extent3d {
            width: ATLAS_WIDTH as u32,
            height: ATLAS_HEIGHT as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        ring_atlas_pixels(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    atlas.sampler = ImageSampler::linear();
    atlas
}

// Cold arc snow rests on the actual exterior edge, not within the progress
// ribbon. The small crop is in the SAME 448px ring coordinates; extending it
// does not change the ring radius or the approved globe placement.
const SNOW_TILE: usize = 256;
const SNOW_ORIGIN_Y: f32 = -250.;
const SNOW_MAX_STEP: usize = 9;
const SNOW_COLUMNS: usize = 5;
const SNOW_WIDTH: usize = SNOW_TILE * SNOW_COLUMNS;
const SNOW_HEIGHT: usize = SNOW_TILE * 2;
fn snow_frame(step: usize) -> Rect {
    let i = step.min(SNOW_MAX_STEP);
    let x = (i % SNOW_COLUMNS * SNOW_TILE) as f32;
    let y = (i / SNOW_COLUMNS * SNOW_TILE) as f32;
    Rect::new(x, y, x + SNOW_TILE as f32, y + SNOW_TILE as f32)
}
fn snow_pixel(x: f32, y: f32, step: usize) -> [u8; 4] {
    if step == 0 {
        return [0; 4];
    }
    let radius = x.hypot(y);
    let angle = x.atan2(-y).rem_euclid(std::f32::consts::TAU);
    let end = ARC_START + ARC_SWEEP * (step.min(SNOW_MAX_STEP) as f32 / RING_STEPS as f32);
    let degrees = angle.to_degrees();
    // Real visible angular envelope and soft frost-to-green transition.
    let fade = 1. - smooth((degrees - 66.) / 24.);
    if radius < RING_RADIUS || fade <= 0. || angle < ARC_START || angle > end {
        return [0; 4];
    }
    let d = arc_center_distance(
        angle,
        radius,
        step.min(SNOW_MAX_STEP) as f32 / RING_STEPS as f32,
    );
    // Rounded softly varied drifts, not a second flat white ring. The largest
    // cap is on the snowy 15° start ledge and thins down the cold quadrant.
    let drift = 7.6 + 2.7 * (angle * 19. + 0.7).sin() + 1.4 * (angle * 44. + 1.2).sin();
    let height = (drift + 3.0 * (1. - smooth((degrees - 18.) / 13.))).max(2.) * fade;
    let outer = RING_HALF_WIDTH + height;
    let inner = RING_HALF_WIDTH - 1.6 * fade;
    let angular = ((angle - ARC_START).min(end - angle) * radius + 0.5).clamp(0., 1.);
    let mask = (d - inner + 0.5).clamp(0., 1.) * (outer - d + 0.5).clamp(0., 1.) * angular * fade;
    if mask <= 0. {
        return [0; 4];
    }
    let crown = smooth((d - inner) / (height + 1.6).max(0.1));
    let base = mix_rgb([126., 181., 207.], [246., 249., 248.], crown);
    let soft = 0.035 * (angle * 31. + d * 0.42).sin();
    let rgb = mix_rgb(base, [218., 238., 244.], (0.11 + soft).clamp(0., 1.));
    [
        rgb[0].round() as u8,
        rgb[1].round() as u8,
        rgb[2].round() as u8,
        (mask * 255.).round() as u8,
    ]
}
fn snow_atlas_pixels() -> Vec<u8> {
    let mut pixels = vec![0; SNOW_WIDTH * SNOW_HEIGHT * 4];
    for step in 1..=SNOW_MAX_STEP {
        for y in 0..SNOW_TILE {
            for x in 0..SNOW_TILE {
                let rgba = snow_pixel(x as f32 + 0.5, SNOW_ORIGIN_Y + y as f32 + 0.5, step);
                let xx = step % SNOW_COLUMNS * SNOW_TILE + x;
                let yy = step / SNOW_COLUMNS * SNOW_TILE + y;
                let i = (yy * SNOW_WIDTH + xx) * 4;
                pixels[i..i + 4].copy_from_slice(&rgba);
            }
        }
    }
    pixels
}
fn snow_atlas() -> Image {
    let mut image = Image::new(
        Extent3d {
            width: SNOW_WIDTH as u32,
            height: SNOW_HEIGHT as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        snow_atlas_pixels(),
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    image
}

// Small independent, shaded alpha silhouettes, not marks on the progress
// texture. They are composited as foreground UI objects at actual arc roots.
const NATURE_SIZE: usize = 80;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NatureKind {
    Snow,
    Ice(u8),
    Grass,
    Leaf,
}
#[derive(Component)]
pub(super) struct NatureDecoration {
    kind: NatureKind,
    after: usize,
    phase: f32,
    height: f32,
    tilt: f32,
    tint: Color,
}
#[derive(Default)]
pub(super) struct NatureMotion {
    epoch: Option<u64>,
    elapsed: f32,
}

fn polygon_alpha(x: f32, y: f32, points: &[(f32, f32)]) -> f32 {
    let mut inside = false;
    let mut distance = f32::INFINITY;
    for i in 0..points.len() {
        let (a, b) = (points[i], points[(i + 1) % points.len()]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-8)).clamp(0., 1.);
        distance = distance.min((x - a.0 - t * dx).hypot(y - a.1 - t * dy));
    }
    (0.5 + if inside { distance } else { -distance }).clamp(0., 1.)
}
fn line_alpha(x: f32, y: f32, a: (f32, f32), b: (f32, f32), width: f32) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(1e-8)).clamp(0., 1.);
    (width + 0.5 - (x - a.0 - t * dx).hypot(y - a.1 - t * dy)).clamp(0., 1.)
}
fn over(pixel: &mut [f32; 4], rgb: [f32; 3], alpha: f32) {
    let a = alpha.clamp(0., 1.);
    let old = pixel[3] * (1. - a);
    let total = a + old;
    if total > 0. {
        for i in 0..3 {
            pixel[i] = (rgb[i] * a + pixel[i] * old) / total;
        }
        pixel[3] = total;
    }
}
const ICICLE_ROOT_Y: f32 = 10.;
const ICICLE_OUTLINES: [&[(f32, f32)]; 9] = [
    &[
        (18., 4.),
        (33., 2.),
        (60., 5.),
        (65., 12.),
        (52., 29.),
        (49., 47.),
        (36., 76.),
        (29., 53.),
        (23., 31.),
        (15., 14.),
    ],
    &[
        (24., 3.),
        (48., 2.),
        (68., 7.),
        (58., 19.),
        (57., 39.),
        (50., 56.),
        (43., 78.),
        (38., 55.),
        (27., 35.),
        (24., 21.),
        (17., 8.),
    ],
    &[
        (13., 5.),
        (27., 2.),
        (52., 3.),
        (69., 8.),
        (62., 18.),
        (57., 38.),
        (48., 51.),
        (44., 78.),
        (38., 61.),
        (31., 46.),
        (26., 23.),
        (17., 16.),
    ],
    &[
        (22., 3.),
        (54., 5.),
        (66., 8.),
        (61., 22.),
        (52., 32.),
        (50., 51.),
        (57., 73.),
        (44., 62.),
        (33., 47.),
        (25., 27.),
        (18., 12.),
    ],
    &[
        (19., 5.),
        (37., 2.),
        (65., 6.),
        (57., 14.),
        (48., 26.),
        (47., 39.),
        (39., 63.),
        (32., 74.),
        (30., 54.),
        (24., 37.),
        (18., 17.),
    ],
    &[
        (15., 4.),
        (39., 2.),
        (66., 5.),
        (70., 11.),
        (59., 23.),
        (61., 39.),
        (50., 47.),
        (45., 64.),
        (39., 78.),
        (32., 61.),
        (29., 42.),
        (20., 29.),
        (16., 13.),
    ],
    &[
        (25., 4.),
        (51., 2.),
        (63., 7.),
        (66., 16.),
        (56., 29.),
        (52., 50.),
        (34., 72.),
        (31., 57.),
        (32., 42.),
        (22., 20.),
        (19., 9.),
    ],
    &[
        (17., 4.),
        (35., 2.),
        (64., 3.),
        (68., 10.),
        (59., 20.),
        (50., 42.),
        (55., 58.),
        (49., 76.),
        (38., 63.),
        (29., 42.),
        (27., 22.),
        (17., 15.),
    ],
    &[
        (27., 4.),
        (43., 2.),
        (66., 6.),
        (60., 18.),
        (63., 32.),
        (48., 52.),
        (42., 77.),
        (34., 58.),
        (30., 36.),
        (22., 22.),
        (19., 10.),
    ],
];

fn nature_pixel(kind: NatureKind, x: f32, y: f32) -> [u8; 4] {
    let mut p = [0.; 4];
    match kind {
        NatureKind::Snow => {} // Snow uses the separate cold-arc atlas.
        NatureKind::Ice(id) => {
            // Every individual has an authored, different irregular silhouette.
            // No common shelf, repeated rows, or scaled copies of one outline.
            let shape = ICICLE_OUTLINES[id as usize % ICICLE_OUTLINES.len()];
            let mask = polygon_alpha(x, y, shape);
            let tip = shape
                .iter()
                .copied()
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap();
            let t = ((y - 8.) / (tip.1 - 8.).max(1.)).clamp(0., 1.);
            let spine = 40. + (tip.0 - 40.) * t;
            let facet = smooth((x - spine + 23.) / 46.);
            let cold = mix_rgb([204., 238., 246.], [57., 129., 169.], facet);
            let frost = (1. - smooth((y - 8.) / 19.)) * (0.78 + 0.16 * (x * 0.49 + y * 0.25).sin());
            let tinted = mix_rgb(cold, [237., 249., 249.], frost);
            over(&mut p, tinted, mask * 0.97);
            // An uneven bright facet follows the individual leaning tip; the
            // translucent-looking edge and frosted neck remain one connected shape.
            let glint = line_alpha(
                x,
                y,
                (29. + (id % 3) as f32, 9.),
                (tip.0 - 1.6, tip.1 - 3.),
                1.05,
            );
            over(&mut p, [228., 250., 255.], glint * mask * 0.63);
            let shadow = line_alpha(x, y, (54., 12.), (tip.0 + 1.3, tip.1 - 5.), 0.8);
            over(&mut p, [35., 94., 145.], shadow * mask * 0.26);
        }
        NatureKind::Grass => {
            // Layer broad and fine tapering curved blades with asymmetric
            // silhouette, dark roots and sunlit tips. No flat glyph surface.
            for (root, tip, h, w, shade) in [
                (16., 3., 46., 6., 0.15),
                (26., 12., 65., 7., 0.32),
                (36., 31., 71., 7., 0.46),
                (47., 57., 60., 8., 0.24),
                (59., 75., 48., 6., 0.42),
                (31., 18., 39., 5., 0.65),
                (44., 48., 76., 7., 0.72),
                (54., 68., 36., 5., 0.61),
                (39., 25., 53., 6., 0.56),
            ] {
                let mut pts = [(0., 0.); 14];
                for j in 0..=6 {
                    let t = j as f32 / 6.;
                    let xx = root + (tip - root) * t * t;
                    let yy = 75. - h * t;
                    pts[j] = (xx - w * (1. - t).powf(0.7) * 0.5, yy);
                }
                for j in (0..=6).rev() {
                    let t = j as f32 / 6.;
                    let xx = root + (tip - root) * t * t;
                    let yy = 75. - h * t;
                    pts[13 - j] = (xx + w * (1. - t).powf(0.7) * 0.5, yy);
                }
                let m = polygon_alpha(x, y, &pts);
                let t = ((75. - y) / h).clamp(0., 1.);
                let dark = mix_rgb([27., 77., 47.], [69., 124., 49.], shade);
                let light = mix_rgb([90., 166., 65.], [176., 214., 99.], shade);
                over(&mut p, mix_rgb(dark, light, smooth(t)), m);
            }
        }
        NatureKind::Leaf => {
            let leaf = [
                (8., 45.),
                (13., 31.),
                (23., 23.),
                (32., 18.),
                (45., 15.),
                (60., 9.),
                (72., 8.),
                (70., 24.),
                (65., 35.),
                (59., 47.),
                (48., 56.),
                (35., 62.),
                (23., 60.),
                (12., 53.),
            ];
            let m = polygon_alpha(x, y, &leaf);
            let diagonal = ((x + y - 55.) / 45.).clamp(0., 1.);
            let base = mix_rgb([236., 157., 47.], [158., 65., 30.], smooth(diagonal));
            over(&mut p, base, m);
            // Midrib and lateral veins inhabit the actual leaf silhouette.
            let vein = line_alpha(x, y, (13., 50.), (69., 12.), 0.9);
            over(&mut p, [252., 203., 98.], vein * m * 0.85);
            for (a, b) in [
                ((28., 40.), (22., 27.)),
                ((37., 34.), (34., 19.)),
                ((45., 28.), (48., 15.)),
                ((28., 40.), (34., 57.)),
                ((40., 32.), (49., 49.)),
                ((51., 24.), (59., 36.)),
            ] {
                over(
                    &mut p,
                    [243., 185., 83.],
                    line_alpha(x, y, a, b, 0.55) * m * 0.65,
                );
            }
            over(
                &mut p,
                [141., 79., 41.],
                line_alpha(x, y, (3., 65.), (19., 47.), 1.25),
            );
        }
    }
    [
        (p[0].round() as u8),
        (p[1].round() as u8),
        (p[2].round() as u8),
        (p[3] * 255.).round() as u8,
    ]
}
fn nature_image(kind: NatureKind) -> Image {
    let mut pixels = Vec::with_capacity(NATURE_SIZE * NATURE_SIZE * 4);
    for y in 0..NATURE_SIZE {
        for x in 0..NATURE_SIZE {
            pixels.extend(nature_pixel(kind, x as f32 + 0.5, y as f32 + 0.5));
        }
    }
    let mut image = Image::new(
        Extent3d {
            width: NATURE_SIZE as u32,
            height: NATURE_SIZE as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    );
    image.sampler = ImageSampler::linear();
    image
}
fn decor_step(degrees: f32) -> usize {
    (((degrees - 15.) / 330.).clamp(0., 1.) * RING_STEPS as f32).ceil() as usize
}
const RING_UI_RADIUS: f32 = RING_RADIUS * RING_UI_SIZE / RING_SIZE as f32;
const RING_UI_HALF: f32 = RING_HALF_WIDTH * RING_UI_SIZE / RING_SIZE as f32;
fn ring_root(degrees: f32, offset: f32) -> (f32, f32) {
    let a = degrees.to_radians();
    let r = RING_UI_RADIUS + offset;
    (CENTER_X + r * a.sin(), CENTER_Y - r * a.cos())
}
// Start cap underside is its actual circular lower silhouette, not the
// radial exterior of the ribbon. Other icicles attach to the true inner
// boundary at the same x and descend in SCREEN gravity coordinates.
fn ice_root(degrees: f32, start_cap: bool, offset: f32) -> (f32, f32) {
    let (x, y) = ring_root(degrees, 0.);
    if start_cap {
        // Each separate neck touches the circular lower cap silhouette at
        // its OWN x, with a small physical overlap into the blue stroke.
        let dy = (RING_UI_HALF * RING_UI_HALF - offset * offset)
            .max(0.)
            .sqrt();
        return (x + offset, y + dy - 2.0);
    }
    let dx = x - CENTER_X;
    let inner = RING_UI_RADIUS - RING_UI_HALF;
    (x, CENTER_Y - (inner * inner - dx * dx).max(0.).sqrt() - 2.0)
}
fn grass_root(degrees: f32) -> (f32, f32) {
    ring_root(degrees, -RING_UI_HALF + 1.1)
}
#[derive(Clone, Copy)]
struct NaturePlacement {
    kind: NatureKind,
    degree: f32,
    offset: f32,
    width: f32,
    height: f32,
    phase: f32,
    tilt: f32,
    tint: [u8; 3],
    tip: bool,
}
// Dense short blades at the trough center; smaller natural clusters taper
// toward autumn and spring. All roots sit on the inside/top edge.
fn nature_placements() -> Vec<NaturePlacement> {
    let cap_angle = (ARC_START + (RING_HALF_WIDTH / RING_RADIUS).asin()).to_degrees();
    let mut out = Vec::new();
    // Five individually shaped icicles from the true rounded start cap. Short
    // asymmetrical neighbours frame one longer icicle; no horizontal bridge.
    for (id, offset, width, height) in [
        (0, -9.0, 5.1, 14.),
        (1, -4.3, 6.0, 21.),
        (2, 1.1, 8.0, 30.),
        (3, 6.4, 6.0, 18.),
        (4, 10.1, 4.9, 11.5),
    ] {
        out.push(NaturePlacement {
            kind: NatureKind::Ice(id),
            degree: cap_angle,
            offset,
            width,
            height,
            phase: 0.,
            tilt: 0.,
            tint: [255; 3],
            tip: true,
        });
    }
    // Restrained, irregular single drops on the cold arc's lower contour.
    for (id, degree, width, height) in [
        (5, 31.7, 7.5, 24.),
        (6, 42.4, 5.4, 13.5),
        (7, 53.8, 6.6, 19.),
        (8, 63.4, 4.6, 10.5),
    ] {
        out.push(NaturePlacement {
            kind: NatureKind::Ice(id),
            degree,
            offset: 0.,
            width,
            height,
            phase: 0.,
            tilt: 0.,
            tint: [255; 3],
            tip: false,
        });
    }
    for (degree, width, height, phase, tint) in [
        (139., 19., 15., 0.4, [208, 233, 196]),
        (149., 25., 19., 1.3, [224, 244, 204]),
        (159., 32., 24., 2.2, [255, 255, 255]),
        (168., 37., 29., 0.6, [241, 255, 222]),
        (177., 40., 34., 1.7, [255, 255, 255]),
        (185., 35., 31., 2.7, [233, 255, 218]),
        (194., 37., 28., 3.7, [255, 248, 203]),
        (203., 30., 23., 4.7, [244, 235, 174]),
        (213., 25., 18., 5.7, [230, 218, 153]),
        (223., 16., 12., 6.4, [212, 191, 126]),
    ] {
        out.push(NaturePlacement {
            kind: NatureKind::Grass,
            degree,
            offset: 0.,
            width,
            height,
            phase,
            tilt: (degree - 180.) * 0.006,
            tint,
            tip: false,
        });
    }
    for (degree, offset, width, height, phase, tilt, tint) in [
        (265., 24., 17., 15., 0.4, -0.6, [252, 218, 148]),
        (280., 25., 26., 22., 1.8, 0.4, [255, 245, 197]),
        (289., -22., 20., 17., 2.7, 1.3, [255, 213, 167]),
        (300., 30., 24., 21., 3.7, -1.1, [255, 226, 160]),
        (309., -25., 18., 16., 4.9, 0.6, [240, 215, 132]),
        (319., 26., 25., 21., 0.9, -0.3, [255, 189, 145]),
        (326., -23., 17., 15., 2.3, 1.4, [255, 238, 172]),
        (335., 17., 15., 14., 5.1, -0.9, [255, 203, 144]),
    ] {
        out.push(NaturePlacement {
            kind: NatureKind::Leaf,
            degree,
            offset,
            width,
            height,
            phase,
            tilt,
            tint,
            tip: false,
        });
    }
    out
}
fn placement_rect(d: NaturePlacement) -> (f32, f32) {
    let (x, y) = match d.kind {
        NatureKind::Ice(_) => ice_root(d.degree, d.tip, d.offset),
        NatureKind::Grass => grass_root(d.degree),
        _ => ring_root(d.degree, d.offset),
    };
    let top = y - match d.kind {
        NatureKind::Ice(_) => d.height * ICICLE_ROOT_Y / 80.,
        NatureKind::Grass => d.height * 75. / 80.,
        _ => d.height * 0.5,
    };
    (x - d.width * 0.5, top)
}
fn ice_reveal_step(d: NaturePlacement) -> usize {
    let (x, y) = ice_root(d.degree, d.tip, d.offset);
    let scale = RING_SIZE as f32 / RING_UI_SIZE;
    let dx = (x - CENTER_X) * scale;
    let dy = (y - CENTER_Y) * scale;
    let radius = dx.hypot(dy);
    let angle = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU);
    (1..=RING_STEPS)
        .find(|step| arc_coverage(angle, radius, *step as f32 / RING_STEPS as f32) > 0.8)
        .unwrap_or(RING_STEPS)
}
// Icicle textures are authored in an 80x80 atlas cell, then intentionally
// stretched to the individual tall placement rectangle (as in the approved
// CPU preview). Auto would fit the square instead of the full rectangle.
fn nature_image_node(kind: NatureKind, handle: Handle<Image>) -> ImageNode {
    if matches!(kind, NatureKind::Ice(_)) {
        ImageNode::new(handle).with_mode(NodeImageMode::Stretch)
    } else {
        ImageNode::new(handle)
    }
}

fn spawn_nature(commands: &mut Commands, parent: Entity, images: &mut Assets<Image>) {
    let grass = images.add(nature_image(NatureKind::Grass));
    let leaf = images.add(nature_image(NatureKind::Leaf));
    let snow = images.add(snow_atlas());
    let scale = RING_UI_SIZE / RING_SIZE as f32;
    let mut node = pos(
        CENTER_X,
        CENTER_Y + SNOW_ORIGIN_Y * scale,
        SNOW_TILE as f32 * scale,
        SNOW_TILE as f32 * scale,
    );
    node.display = Display::None;
    commands.spawn((
        Name::new("E341 snow resting on cold outer arc"),
        ChildOf(parent),
        NatureDecoration {
            kind: NatureKind::Snow,
            after: 1,
            phase: 0.,
            height: 0.,
            tilt: 0.,
            tint: Color::WHITE,
        },
        Pickable::IGNORE,
        ImageNode {
            rect: Some(snow_frame(0)),
            ..ImageNode::new(snow)
        },
        UiTransform::IDENTITY,
        node,
    ));
    for d in nature_placements() {
        let handle = match d.kind {
            NatureKind::Ice(_) => images.add(nature_image(d.kind)),
            NatureKind::Grass => grass.clone(),
            NatureKind::Leaf => leaf.clone(),
            NatureKind::Snow => continue,
        };
        let (left, top) = placement_rect(d);
        let mut node = pos(left, top, d.width, d.height);
        node.display = Display::None;
        let tint = Color::srgb_u8(d.tint[0], d.tint[1], d.tint[2]);
        commands.spawn((
            Name::new("E341 organic seasonal foreground"),
            ChildOf(parent),
            NatureDecoration {
                kind: d.kind,
                after: if matches!(d.kind, NatureKind::Ice(_)) {
                    ice_reveal_step(d)
                } else {
                    decor_step(d.degree)
                },
                phase: d.phase,
                height: d.height,
                tilt: d.tilt,
                tint,
            },
            Pickable::IGNORE,
            nature_image_node(d.kind, handle),
            UiTransform::IDENTITY,
            node,
        ));
    }
}
fn nature_pose(d: &NatureDecoration, step: usize, elapsed: f32, quiet: bool) -> UiTransform {
    let t = elapsed * 0.85 + d.phase;
    match d.kind {
        NatureKind::Snow | NatureKind::Ice(_) => UiTransform::IDENTITY,
        NatureKind::Grass => {
            let grow =
                (0.45 + 0.55 * (step.saturating_sub(d.after) as f32 / 3.).clamp(0., 1.)).min(1.);
            let angle = d.tilt + if quiet { 0. } else { t.sin() * 0.025 };
            let (sin, cos) = angle.sin_cos();
            let root = d.height * (75. / 80. - 0.5);
            // Compensate rotation AND growth about the UI node center so the
            // actual base remains planted in the ring at every frame.
            UiTransform {
                scale: Vec2::new(1., grow),
                translation: Val2::px(sin * root * grow, root * (1. - cos * grow)),
                rotation: Rot2::radians(angle),
            }
        }
        NatureKind::Leaf => UiTransform {
            translation: if quiet {
                Val2::ZERO
            } else {
                Val2::px(
                    (t * 1.1).sin() * 6. + (t * 2.0).cos() * 1.5,
                    (t * 0.8).cos() * 5.,
                )
            },
            rotation: Rot2::radians(d.tilt + if quiet { 0. } else { t.sin() * 0.28 }),
            ..UiTransform::IDENTITY
        },
    }
}

// A finite real offscreen warm-up can compile/upload the ordinary existing
// globe before the first loading overlay. It cannot grant a loading gate and
// does not claim a render receipt; after 18 actual eligible frames it stops.
const PORTRAIT_WARMUP_FRAMES: u8 = 18;
#[derive(Default)]
pub(super) struct PortraitWarmup {
    used: u8,
}
impl PortraitWarmup {
    fn camera_on(&mut self, loading: bool, mesh_ready: bool) -> bool {
        if !mesh_ready {
            return false;
        }
        let warm = self.used < PORTRAIT_WARMUP_FRAMES;
        if warm {
            self.used += 1;
        }
        loading || warm
    }
}

#[derive(Component)]
pub(super) struct Turntable;
#[derive(Component)]
pub(super) struct Portrait;
#[derive(Component)]
pub(super) struct View;

fn set_rect(node: &mut Node, x: f32, y: f32, w: f32) {
    node.left = px(x);
    node.top = px(y);
    node.width = px(w);
}
fn portrait_rect(node: &mut Node, ring: bool, full: bool) {
    let (x, y, w) = if full {
        let w = if ring { RING_UI_SIZE } else { GLOBE_SIZE };
        (CENTER_X - w * 0.5, CENTER_Y - w * 0.5, w)
    } else {
        (208., 125., 184.)
    };
    let desired = (px(x), px(y), px(w), px(w));
    if (node.left, node.top, node.width, node.height) != desired {
        (node.left, node.top, node.width, node.height) = desired;
    }
}

#[derive(Default)]
pub(super) struct LayoutHistory {
    full: bool,
    lines: Vec<(Entity, Node, Justify, bevy::text::FontSize)>,
    back: Option<(Entity, Node)>,
}

#[derive(SystemParam)]
pub(super) struct FullscreenParts<'w, 's> {
    sheet:
        Query<'w, 's, &'static mut ImageNode, (With<Sheet>, Without<ProgressRing>, Without<Back>)>,
    lines: Query<
        'w,
        's,
        (
            Entity,
            &'static CopyLine,
            &'static mut Node,
            &'static mut TextLayout,
            &'static mut TextFont,
            &'static mut TextColor,
        ),
        (Without<LoadingArt>, Without<Meter>, Without<Back>),
    >,
    back: Query<
        'w,
        's,
        (
            Entity,
            &'static mut Node,
            &'static mut ImageNode,
            &'static mut BackgroundColor,
            &'static mut BorderColor,
        ),
        (
            With<Back>,
            Without<LoadingArt>,
            Without<Meter>,
            Without<CopyLine>,
            Without<ProgressRing>,
            Without<Sheet>,
        ),
    >,
}

fn paint_fullscreen(
    parts: &mut FullscreenParts,
    history: &mut LayoutHistory,
    full: bool,
    opacity: f32,
) {
    let was_full = history.full;
    if let Ok(mut sheet) = parts.sheet.single_mut() {
        let tint = Color::WHITE.with_alpha(if full { 0. } else { opacity });
        if sheet.color != tint {
            sheet.color = tint;
        }
    }
    for (id, line, mut node, mut layout, mut font, mut color) in &mut parts.lines {
        if full {
            if !was_full {
                history
                    .lines
                    .push((id, node.clone(), layout.justify, font.font_size));
                let (x, y, w) = match line {
                    CopyLine::Section => (28., 17., 544.),
                    CopyLine::Title => (25., 544., 550.),
                    CopyLine::Hint => (25., 590., 550.),
                    CopyLine::Return => (0., 10., 296.),
                };
                set_rect(&mut node, x, y, w);
                layout.justify = Justify::Center;
                match line {
                    CopyLine::Title => font.font_size = bevy::text::FontSize::Px(34.),
                    CopyLine::Hint => font.font_size = bevy::text::FontSize::Px(20.),
                    _ => {}
                }
            }
            let ink = match line {
                CopyLine::Title | CopyLine::Return => CREAM,
                _ => PALE,
            };
            color.set_if_neq(TextColor(ink.with_alpha(opacity)));
        } else if was_full {
            if let Some((_, old, justify, size)) =
                history.lines.iter().find(|(e, _, _, _)| *e == id)
            {
                node.set_if_neq(old.clone());
                layout.justify = *justify;
                font.font_size = *size;
            }
            // Parent paint already restored the original Ink before this system.
        }
    }
    if let Ok((id, mut node, mut image, mut fill, mut edge)) = parts.back.single_mut() {
        if full {
            if !was_full {
                history.back = Some((id, node.clone()));
                set_rect(&mut node, 152., 650., 296.);
                node.border = UiRect::all(px(1.5));
                node.border_radius = BorderRadius::all(px(12.));
            }
            let tint = Color::WHITE.with_alpha(0.);
            if image.color != tint {
                image.color = tint;
            }
            fill.set_if_neq(BackgroundColor(BUTTON_FILL.with_alpha(opacity)));
            edge.set_if_neq(BorderColor::all(BUTTON_EDGE.with_alpha(opacity)));
        } else if was_full {
            if let Some((old_id, old)) = &history.back {
                if *old_id == id {
                    node.set_if_neq(old.clone());
                }
            }
            fill.set_if_neq(BackgroundColor(Color::NONE));
            edge.set_if_neq(BorderColor::all(Color::NONE));
            let tint = Color::WHITE.with_alpha(opacity);
            if image.color != tint {
                image.color = tint;
            }
            // Existing text tint comes from the parent paint.
        }
    }
    if !full && was_full {
        history.lines.clear();
        history.back = None;
    }
    history.full = full;
}

pub(super) fn spawn(
    mut commands: Commands,
    sheet: Query<Entity, With<Sheet>>,
    back: Query<Entity, With<Back>>,
    server: Res<AssetServer>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let Ok(parent) = sheet.single() else { return };
    if let Ok(back) = back.single() {
        commands
            .entity(back)
            .insert((BackgroundColor(Color::NONE), BorderColor::all(Color::NONE)));
    }
    let layer = RenderLayers::layer(61);
    let target = images.add(Image::new_target_texture(
        768,
        768,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let mesh = server.load(
        GltfAssetLabel::Primitive {
            mesh: 0,
            primitive: 0,
        }
        .from_asset("ui/winterwald.glb"),
    );
    commands.spawn((
        Name::new("Winterwald"),
        Turntable,
        Mesh3d(mesh),
        layer.clone(),
        MeshMaterial3d(materials.add(StandardMaterial {
            unlit: true,
            ..default()
        })),
    ));
    commands.spawn((
        Name::new("Fieldbook miniature"),
        View,
        Camera3d::default(),
        Camera {
            order: -51,
            is_active: false,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            ..default()
        },
        RenderTarget::Image(target.clone().into()),
        Tonemapping::None,
        layer,
        Projection::Perspective(PerspectiveProjection {
            fov: 0.56,
            ..default()
        }),
        Transform::from_xyz(0., 1.45, 6.05).looking_at(Vec3::ZERO, Vec3::Y),
        Msaa::Off,
    ));
    commands.spawn((
        ChildOf(parent),
        Portrait,
        LoadingArt,
        Pickable::IGNORE,
        ImageNode::new(target),
        pos(208., 125., 184., 184.),
    ));
    commands.spawn((
        Name::new("E341 confirmed circular loading progress"),
        ChildOf(parent),
        Portrait,
        ProgressRing::default(),
        LoadingArt,
        Pickable::IGNORE,
        ImageNode {
            rect: Some(ring_frame(0)),
            ..ImageNode::new(images.add(ring_atlas()))
        },
        pos(208., 125., 184., 184.),
    ));
    spawn_nature(&mut commands, parent, &mut images);
}

pub(super) fn rotate(
    model: Res<LoadingScreen>,
    settings: Option<Res<FieldState>>,
    time: Res<Time<Real>>,
    mut world: Query<&mut Transform, With<Turntable>>,
    mut epoch: Local<Option<u64>>,
) {
    if !model.blocks_input() {
        return;
    }
    let Ok(mut pose) = world.single_mut() else {
        return;
    };
    if *epoch != model.epoch() || settings.is_some_and(|s| s.quiet) {
        *epoch = model.epoch();
        pose.rotation = Quat::IDENTITY;
    } else {
        // Presentation animation only. Never catch up a blocked world-build frame.
        pose.rotate_y(time.delta_secs().min(0.05) * std::f32::consts::TAU / 16.);
    }
}

// The session samples readiness after transform and visibility propagation.
// Switch the artwork during UI layout without imposing a second propagation.
pub(super) fn update(
    model: Res<LoadingScreen>,
    settings: Option<Res<FieldState>>,
    time: Res<Time<Real>>,
    meshes: Res<Assets<Mesh>>,
    images: Res<Assets<Image>>,
    world: Query<&Mesh3d, With<Turntable>>,
    mut camera: Query<&mut Camera, With<View>>,
    mut artwork: Query<(&mut Node, Has<Portrait>, Has<ProgressRing>), With<LoadingArt>>,
    mut ring: Query<(&mut ProgressRing, &mut ImageNode)>,
    meter: Query<&ChildOf, With<Meter>>,
    mut tracks: Query<
        &mut Node,
        (
            Without<LoadingArt>,
            Without<Meter>,
            Without<CopyLine>,
            Without<Back>,
            Without<NatureDecoration>,
        ),
    >,
    mut decor: Query<
        (
            &NatureDecoration,
            &mut Node,
            &mut UiTransform,
            &mut ImageNode,
        ),
        (
            Without<LoadingArt>,
            Without<ProgressRing>,
            Without<Sheet>,
            Without<Back>,
            Without<Meter>,
            Without<CopyLine>,
        ),
    >,
    mut nature_motion: Local<NatureMotion>,
    mut parts: FullscreenParts,
    mut history: Local<LayoutHistory>,
    mut warmup: Local<PortraitWarmup>,
) {
    let on = model.blocks_input();
    let mut active = false;
    if let Ok(mut view) = camera.single_mut() {
        let ready = world.single().is_ok_and(|mesh| meshes.contains(mesh.id()));
        active = on && ready;
        let render = warmup.camera_on(on, ready);
        if view.is_active != render {
            view.is_active = render;
        }
    }
    if !on {
        return;
    }
    let mut ring_active = false;
    let mut displayed_step = 0;
    let quiet = settings.as_ref().is_some_and(|s| s.quiet);
    if let Ok((mut state, mut image)) = ring.single_mut() {
        ring_active = active && images.contains(image.image.id());
        let count = model.gates.ordered().iter().filter(|&&b| b).count();
        let instant = quiet || model.phase != Phase::Building;
        let step = state.advance(model.epoch(), count, instant, time.delta_secs());
        displayed_step = step;
        let rect = Some(ring_frame(step));
        if image.rect != rect {
            image.rect = rect;
        }
        // The parent paint owns opacity and applies it to every LoadingArt.
    }
    let full = ring_active && parts.sheet.single().is_ok();
    paint_fullscreen(&mut parts, &mut history, full, model.opacity);
    if nature_motion.epoch != model.epoch() || quiet {
        nature_motion.epoch = model.epoch();
        nature_motion.elapsed = 0.;
    } else if full && model.phase == Phase::Building && time.delta_secs().is_finite() {
        nature_motion.elapsed = (nature_motion.elapsed + time.delta_secs().clamp(0., 0.05)) % 1000.;
    }
    for (d, mut node, mut pose, mut image) in &mut decor {
        let visible = full && displayed_step >= d.after;
        let display = if visible {
            Display::Flex
        } else {
            Display::None
        };
        if node.display != display {
            node.display = display;
        }
        if visible {
            pose.set_if_neq(nature_pose(d, displayed_step, nature_motion.elapsed, quiet));
            if d.kind == NatureKind::Snow {
                let rect = Some(snow_frame(displayed_step));
                if image.rect != rect {
                    image.rect = rect;
                }
            }
            let tint = d.tint.with_alpha(model.opacity);
            if image.color != tint {
                image.color = tint;
            }
        }
    }
    for (mut node, planet, progress) in &mut artwork {
        if planet {
            portrait_rect(&mut node, progress, full);
        }
        let show = if progress {
            ring_active
        } else {
            planet == active
        };
        let display = if show { Display::Flex } else { Display::None };
        if node.display != display {
            node.display = display;
        }
    }
    // The parent's accurate straight meter remains a fallback if the globe OR
    // ring is absent. Its track is identified only through the existing Meter
    // child relationship; no unrelated UI node or layout gets touched.
    if let Ok(meter) = meter.single() {
        if let Ok(mut track) = tracks.get_mut(meter.parent()) {
            let display = if ring_active {
                Display::None
            } else {
                Display::Flex
            };
            if track.display != display {
                track.display = display;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn individual_icicles_stretch_but_other_nature_keeps_auto() {
        let mut ice_count = 0;
        for placement in nature_placements() {
            let node = nature_image_node(placement.kind, Handle::default());
            if matches!(placement.kind, NatureKind::Ice(_)) {
                assert_eq!(node.image_mode, NodeImageMode::Stretch);
                ice_count += 1;
            } else {
                assert_eq!(node.image_mode, NodeImageMode::Auto);
            }
        }
        assert_eq!(ice_count, 9);
        assert_eq!(
            nature_image_node(NatureKind::Snow, Handle::default()).image_mode,
            NodeImageMode::Auto
        );
    }

    #[test]
    fn progress_only_moves_toward_confirmed_gates_and_resets() {
        let mut state = ProgressRing::default();
        assert_eq!(state.advance(Some(1), 0, false, 1_000.), 0);
        assert_eq!(state.advance(Some(1), 2, false, f32::NAN), 0);
        for _ in 0..20 {
            assert!(state.advance(Some(1), 2, false, 0.05) <= 12);
        }
        assert_eq!(state.advance(Some(1), 2, false, 0.05), 12);
        assert_eq!(state.advance(Some(1), 1, false, 0.), 6);
        assert_eq!(state.advance(Some(1), 6, false, 0.), 36);
        assert_eq!(state.advance(Some(2), 0, false, 1_000.), 0);
        assert_eq!(state.advance(Some(2), 4, true, 0.), 24);
        assert_eq!(state.advance(None, 6, true, 0.), 0);
    }

    fn sample(turn: f32) -> RingSample {
        RingSample {
            angle: ARC_START + turn * ARC_SWEEP,
            radius: RING_RADIUS,
            shade: 1.,
        }
    }

    #[test]
    fn exact_clockwise_arc_with_seasons_and_no_early_fill() {
        let track = sample(0.25).rgba(0);
        assert_eq!(sample(0.05).rgba(0), track);
        assert_eq!(sample(0.25).rgba(STEPS_PER_GATE), track);
        let blue = sample(0.05).rgba(STEPS_PER_GATE);
        assert!(blue[2] > blue[0] && blue[2] > blue[1]);
        let green = sample(0.49).rgba(24);
        assert!(green[1] > green[0] && green[1] > green[2]);
        let brown = sample(0.76).rgba(36);
        assert!(brown[0] > brown[1] && brown[1] > brown[2]);
        let orange = sample(0.97).rgba(36);
        assert!(orange[0] > orange[1] && orange[1] > orange[2]);
        assert_eq!(sample(0.99).rgba(35), track);
        assert_ne!(sample(0.99).rgba(36), track);
        // UI coordinates: north→east→south→west (not counterclockwise).
        let c = RING_SIZE / 2;
        let r = RING_RADIUS as usize;
        let north = RingSample::at(c, c - r).unwrap().angle;
        let east = RingSample::at(c + r - 1, c).unwrap().angle;
        let south = RingSample::at(c - 1, c + r - 1).unwrap().angle;
        let west = RingSample::at(c - r, c - 1).unwrap().angle;
        assert!(north < east && east < south && south < west);
    }

    #[test]
    fn ui_switches_between_actual_globe_and_logo_meter_fallback() {
        // No RenderApp, GPU, GLB load, or world session: exercise the exact
        // production ECS update and its fallback relationship in isolation.
        let mut app = App::new();
        let mut screen = LoadingScreen::default();
        screen.render_available = true;
        let epoch = screen.begin(super::super::Route::New).unwrap();
        screen.observe(
            epoch,
            super::super::Gates {
                session: true,
                ..default()
            },
        );
        app.insert_resource(screen)
            .insert_resource(Time::<Real>::default())
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<Image>>()
            .add_systems(Update, update);
        let world = app.world_mut();
        let sheet = world
            .spawn((Sheet, ImageNode::default(), Node::default()))
            .id();
        let logo = world.spawn((LoadingArt, Node::default())).id();
        let portrait = world.spawn((LoadingArt, Portrait, Node::default())).id();
        let ring_image = world.resource_mut::<Assets<Image>>().add(Image::default());
        let ring = world
            .spawn((
                LoadingArt,
                Portrait,
                ProgressRing::default(),
                Node::default(),
                ImageNode::new(ring_image.clone()),
            ))
            .id();
        let track = world.spawn(Node::default()).id();
        world.spawn((Meter, ChildOf(track), Node::default()));
        let view = world
            .spawn((
                View,
                Camera {
                    is_active: false,
                    ..default()
                },
            ))
            .id();
        let globe = world.spawn((Turntable, Mesh3d::default())).id();
        app.update();
        let display = |app: &App, id| app.world().get::<Node>(id).unwrap().display;
        assert_eq!(display(&app, logo), Display::Flex);
        assert_eq!(display(&app, track), Display::Flex);
        assert_eq!(display(&app, portrait), Display::None);
        assert_eq!(display(&app, ring), Display::None);
        let mesh = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(Cuboid::default());
        app.world_mut().entity_mut(globe).insert(Mesh3d(mesh));
        app.update();
        assert!(app.world().get::<Camera>(view).unwrap().is_active);
        assert_eq!(display(&app, logo), Display::None);
        assert_eq!(display(&app, track), Display::None);
        assert_eq!(display(&app, portrait), Display::Flex);
        assert_eq!(display(&app, ring), Display::Flex);
        assert_eq!(
            app.world().get::<ImageNode>(sheet).unwrap().color.alpha(),
            0.
        );
        assert_eq!(
            app.world().get::<Node>(portrait).unwrap().width,
            px(GLOBE_SIZE)
        );
        app.world_mut()
            .resource_mut::<Assets<Image>>()
            .remove(ring_image.id());
        app.update();
        assert_eq!(display(&app, ring), Display::None);
        assert_eq!(display(&app, track), Display::Flex);
        assert_eq!(display(&app, portrait), Display::Flex);
        assert_eq!(
            app.world().get::<ImageNode>(sheet).unwrap().color.alpha(),
            1.
        );
        assert_eq!(app.world().get::<Node>(portrait).unwrap().width, px(184.));
    }

    #[test]
    fn large_cover_fits_original_responsive_canvas_and_globe_silhouette() {
        // Independent source audit of all 169,703 actual dbcee9e4 GLB
        // positions: radial bound 1.625342 m, camera distance hypot(6.05,1.45).
        // A bounding sphere gives conservative projected radius at any yaw.
        let r = 1.625342_f32;
        let d = 6.05_f32.hypot(1.45);
        let projected = r / (d * d - r * r).sqrt() / (0.56_f32 * 0.5).tan() * GLOBE_SIZE * 0.5;
        let ring_inner = (RING_RADIUS - RING_HALF_WIDTH) * RING_UI_SIZE / RING_SIZE as f32;
        assert!(ring_inner - projected > 6.);
        assert!(CENTER_X - RING_UI_SIZE / 2. > 0. && CENTER_X + RING_UI_SIZE / 2. < 600.);
        assert!(CENTER_Y - RING_UI_SIZE / 2. > 40. && CENTER_Y + RING_UI_SIZE / 2. < 544.);
        assert!(650. + 48. < 704.);
    }

    #[test]
    fn organic_silhouettes_are_separate_and_require_real_arc() {
        for k in [NatureKind::Ice(2), NatureKind::Grass, NatureKind::Leaf] {
            assert_eq!(nature_pixel(k, 0.5, 0.5)[3], 0);
            let mut opaque = 0;
            for y in 0..80 {
                for x in 0..80 {
                    if nature_pixel(k, x as f32 + 0.5, y as f32 + 0.5)[3] > 180 {
                        opaque += 1;
                    }
                }
            }
            assert!(opaque > 150 && opaque < 5000, "{k:?} occupied {opaque}");
        }
        assert!(decor_step(32.) < decor_step(169.) && decor_step(169.) < decor_step(307.));
        assert_eq!(decor_step(345.), RING_STEPS);
        for deg in [0_f32, 5., 10., 350., 355.] {
            assert_eq!(arc_coverage(deg.to_radians(), RING_RADIUS, 1.), 0.);
        }
        // Fixed and advancing rounded ends are tangent to angular boundaries,
        // not beyond them except the one-pixel antialias fringe.
        assert!(arc_coverage(15_f32.to_radians(), RING_RADIUS, 1.) < 0.7);
        assert!(arc_coverage(345_f32.to_radians(), RING_RADIUS, 1.) < 0.7);
        let end = ARC_START + ARC_SWEEP / 3.;
        assert!(arc_coverage(end - 0.05, RING_RADIUS, 1. / 3.) > 0.8);
        assert_eq!(arc_coverage(end + 0.02, RING_RADIUS, 1. / 3.), 0.);
        assert_eq!(arc_coverage(ARC_START, RING_RADIUS, 0.), 0.);
    }

    #[test]
    fn cold_snow_cap_clings_above_actual_outer_arc_without_gap_or_progress_cover() {
        let px = |angle: f32, r: f32, step| {
            snow_pixel(
                r * angle.to_radians().sin(),
                -r * angle.to_radians().cos(),
                step,
            )[3]
        };
        assert_eq!(px(30., RING_RADIUS, 6), 0);
        assert_eq!(px(8., RING_RADIUS + RING_HALF_WIDTH + 3., 36), 0);
        assert_eq!(px(350., RING_RADIUS + RING_HALF_WIDTH + 3., 36), 0);
        assert_eq!(px(65., RING_RADIUS + RING_HALF_WIDTH + 3., 1), 0);
        assert_eq!(px(30., RING_RADIUS + RING_HALF_WIDTH + 3., 0), 0);
        assert!(px(30., RING_RADIUS + RING_HALF_WIDTH + 3., 6) > 180);
        assert_eq!(px(95., RING_RADIUS + RING_HALF_WIDTH + 3., 36), 0);
        assert!(px(20., RING_RADIUS + RING_HALF_WIDTH + 3., 1) > 100);
        assert_eq!(snow_atlas_pixels().len(), SNOW_WIDTH * SNOW_HEIGHT * 4);
    }

    #[test]
    fn art_roots_follow_real_cap_and_inner_trough() {
        let placements = nature_placements();
        let tip = placements[0];
        assert!(tip.tip && matches!(tip.kind, NatureKind::Ice(_)));
        let (x, y) = ice_root(tip.degree, true, tip.offset);
        let (cx, cy) = ring_root(tip.degree, 0.);
        assert!(
            (x - cx - tip.offset).abs() < 0.001
                && (y - cy - (RING_UI_HALF * RING_UI_HALF - tip.offset * tip.offset).sqrt() + 2.)
                    .abs()
                    < 0.001
        );
        let (left, top) = placement_rect(tip);
        assert!(
            (left + tip.width * 0.5 - x).abs() < 0.001
                && (top + tip.height * ICICLE_ROOT_Y / 80. - y).abs() < 0.001
        );
        let mut grass_count = 0;
        let mut leaf_count = 0;
        for d in placements {
            if d.kind == NatureKind::Grass {
                let (x, y) = grass_root(d.degree);
                let (left, top) = placement_rect(d);
                assert!(
                    ((x - CENTER_X).hypot(y - CENTER_Y) - (RING_UI_RADIUS - RING_UI_HALF + 1.1))
                        .abs()
                        < 0.001
                );
                assert!(
                    (left + d.width * 0.5 - x).abs() < 0.001
                        && (top + d.height * 75. / 80. - y).abs() < 0.001
                );
                if (d.degree - 180.).abs() < 12. {
                    assert!(top > CENTER_Y + 173.58);
                }
                grass_count += 1;
            } else if d.kind == NatureKind::Leaf {
                leaf_count += 1;
            }
        }
        assert!(grass_count >= 10 && leaf_count >= 8);
        let mut warm = PortraitWarmup::default();
        assert!(!warm.camera_on(false, false));
        for _ in 0..PORTRAIT_WARMUP_FRAMES {
            assert!(warm.camera_on(false, true));
        }
        assert!(!warm.camera_on(false, true));
        assert!(warm.camera_on(true, true));
    }

    #[test]
    fn individual_icicles_have_distinct_connected_necks_and_confirmed_physical_anchors() {
        let mut masks = std::collections::BTreeSet::new();
        let mut cap = 0;
        let mut scattered = 0;
        for d in nature_placements() {
            let NatureKind::Ice(id) = d.kind else {
                continue;
            };
            assert_eq!(d.tilt, 0.); // screen gravity, never radial rotation
            assert!(nature_pixel(d.kind, 40., ICICLE_ROOT_Y)[3] > 220);
            let (x, y) = ice_root(d.degree, d.tip, d.offset);
            let (left, top) = placement_rect(d);
            assert!(
                (left + d.width * 0.5 - x).abs() < 0.001
                    && (top + d.height * ICICLE_ROOT_Y / 80. - y).abs() < 0.001
            );
            let sc = RING_SIZE as f32 / RING_UI_SIZE;
            let dx = (x - CENTER_X) * sc;
            let dy = (y - CENTER_Y) * sc;
            let angle = dx.atan2(-dy).rem_euclid(std::f32::consts::TAU);
            let radius = dx.hypot(dy);
            let step = ice_reveal_step(d);
            assert!(arc_coverage(angle, radius, step as f32 / RING_STEPS as f32) > 0.8);
            if step > 1 {
                assert!(arc_coverage(angle, radius, (step - 1) as f32 / RING_STEPS as f32) <= 0.8);
            }
            if d.tip {
                cap += 1;
            } else {
                scattered += 1;
            }
            let mut mask = Vec::new();
            for yy in 0..80 {
                for xx in 0..80 {
                    mask.push(nature_pixel(d.kind, xx as f32 + 0.5, yy as f32 + 0.5)[3] > 127);
                }
            }
            assert!(masks.insert(mask.clone()), "duplicate silhouette {id}");
            // All occupied rows describe one silhouette, not the old separate
            // shelf/row of dangling pieces. This includes the frosted neck.
            let mut occupied = false;
            let mut ended = false;
            for row in mask.chunks_exact(80) {
                let count = row.iter().filter(|&&b| b).count();
                if count > 0 {
                    assert!(!ended, "detached vertical part {id}");
                    occupied = true;
                    let a = row.iter().position(|&b| b).unwrap();
                    let b = row.iter().rposition(|&b| b).unwrap();
                    assert_eq!(count, b - a + 1, "split single shape {id}");
                } else if occupied {
                    ended = true;
                }
            }
        }
        assert_eq!((cap, scattered, masks.len()), (5, 4, 9));
    }

    #[test]
    fn atlas_frames_are_disjoint_and_have_clear_centers_and_edges() {
        let pixels = ring_atlas_pixels();
        assert_eq!(pixels.len(), ATLAS_WIDTH * ATLAS_HEIGHT * 4);
        for step in 0..=RING_STEPS {
            let frame = ring_frame(step);
            let x = frame.min.x as usize;
            let y = frame.min.y as usize;
            let alpha = |xx, yy| pixels[((y + yy) * ATLAS_WIDTH + x + xx) * 4 + 3];
            assert_eq!(alpha(0, 0), 0);
            assert_eq!(alpha(RING_SIZE / 2, RING_SIZE / 2), 0);
            assert_eq!(
                alpha(RING_SIZE / 2, RING_SIZE / 2 - RING_RADIUS as usize),
                0
            );
            assert_eq!(
                alpha(RING_SIZE / 2 + RING_RADIUS as usize - 1, RING_SIZE / 2),
                255
            );
            assert!(frame.max.x <= ATLAS_WIDTH as f32 && frame.max.y <= ATLAS_HEIGHT as f32);
        }
        assert!(
            arc_coverage(
                std::f32::consts::FRAC_PI_2,
                RING_RADIUS + RING_HALF_WIDTH,
                1.
            ) > 0.
        );
    }
}
