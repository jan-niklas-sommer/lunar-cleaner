//! Local E265 chart. Terrain ink is immutable. It is never queried for
//! snow, targets or routing. The loupe samples only E243, one texel at a
//! time, and is withdrawn immediately if its confirmed frontier changes.
use crate::{
    global_decor_stream::{DecorAnchor, DecorResident},
    global_map_adapter::MapPlayerPose,
    layout::VegetationKind,
    restscanner::survey::{direction, relative},
    terrain::ForestTerrain,
    thaw::{FULL_FROST, FrostCell, FrostSurface},
};
use bevy::{
    asset::RenderAssetUsages,
    math::{DVec2, DVec3},
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::borrow::Borrow;

pub const SIDE: usize = 432;
pub const MAX_LOCAL_DECOR: usize = 4096;
const C: f32 = SIDE as f32 * 0.5;
const R: f32 = C - 19.;
const GRID: usize = 41;
const SAMPLE_BUDGET: usize = 192;
const IMAGE_ROWS: usize = 32;
const LENS_ROWS: usize = 12;
const INK: [u8; 3] = [35, 75, 73];
const DARK: [u8; 3] = [21, 58, 65];
const PAPER: [u8; 3] = [255, 241, 207];
const RUST: [u8; 3] = [161, 64, 33];
type Ink = [u8; 3];

pub fn texture(width: usize, pixels: Vec<u8>) -> Image {
    Image::new(
        Extent3d {
            width: width as u32,
            height: width as u32,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        pixels,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    )
}
fn mix(a: Ink, b: Ink, t: f32) -> Ink {
    let t = t.clamp(0., 1.);
    std::array::from_fn(|i| {
        (f32::from(a[i]) + (f32::from(b[i]) - f32::from(a[i])) * t).round() as u8
    })
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub pose: MapPlayerPose,
    pub window_m: f64,
    pub world_m: f64,
    pub detail: Option<(FrostCell, u64)>,
    pub remote: bool,
    pub revision: u64,
}
impl View {
    pub fn new(
        player: MapPlayerPose,
        range: f64,
        surface: &FrostSurface,
        detail: Option<(FrostCell, u64)>,
    ) -> Option<Self> {
        let world_m = surface.radius_m();
        let (pose, window_m) = if let Some((cell, _)) = detail {
            let d = surface.cell_direction(cell)?;
            let side = surface.tile_edge() as f64;
            // Keep the focus cell visible across different face distortions.
            let resolution = surface.face_resolution() as f64;
            (
                MapPlayerPose::new(d, player.heading).ok()?,
                (side * 2. * world_m / resolution).min(range),
            )
        } else {
            (player, range)
        };
        (window_m.is_finite() && window_m > 0.).then_some(Self {
            pose,
            window_m,
            world_m,
            detail,
            remote: false,
            revision: 0,
        })
    }
    /// The pointer and the lens use exactly the same texel centres. The
    /// overlaid crosshair, grain and ink are never interpreted as frost.
    pub fn lens_cell(&self, surface: &FrostSurface, pixel: Vec2) -> Option<FrostCell> {
        self.detail?;
        let p = pixel.floor() + Vec2::splat(0.5 - C);
        if !p.is_finite() || p.length_squared() > R * R || surface.radius_m() != self.world_m {
            return None;
        }
        surface.cell_at(self.lens_direction(p))
    }
    fn lens_direction(&self, p: Vec2) -> DVec3 {
        direction(
            self.pose,
            p.as_dvec2() * (self.window_m / f64::from(R)),
            self.world_m,
        )
    }
    pub fn point(&self, dir: DVec3) -> Vec2 {
        self.offset(dir) + Vec2::splat(C)
    }
    fn offset(&self, dir: DVec3) -> Vec2 {
        (relative(self.pose, dir, self.world_m) / self.window_m).as_vec2() * R
    }
    pub fn contains(&self, dir: DVec3) -> bool {
        self.offset(dir).length_squared() <= R * R + 0.01
    }
}

pub struct Chart {
    pub view: View,
    heights: [f32; GRID * GRID],
    samples: [u8; GRID * GRID],
    low: f32,
    high: f32,
    sampled: usize,
    row: usize,
    pixels: Vec<u8>,
}
impl Chart {
    pub fn new(view: View) -> Self {
        Self {
            view,
            heights: [0.; GRID * GRID],
            samples: [0; GRID * GRID],
            low: f32::MAX,
            high: f32::MIN,
            sampled: 0,
            row: 0,
            pixels: vec![0; SIDE * SIDE * 4],
        }
    }
    pub fn ready(&self) -> bool {
        self.row == SIDE
    }
    /// Maximum 192 local E242 height samples or 12 × 432 scalar reads per
    /// step. Never resample a completed chart just because the camera moved.
    pub fn step(
        &mut self,
        terrain: &ForestTerrain,
        surface: &FrostSurface,
        local: impl Iterator<Item = impl Borrow<DecorResident>>,
    ) -> Result<bool, String> {
        if self.ready() {
            return Ok(false);
        }
        if self.view.detail.is_none() && self.sampled < GRID * GRID {
            let to = (self.sampled + SAMPLE_BUDGET).min(GRID * GRID);
            for i in self.sampled..to {
                let p = DVec2::new((i % GRID) as f64, (i / GRID) as f64) * 2. / (GRID - 1) as f64
                    - DVec2::ONE;
                let d = direction(self.view.pose, p * self.view.window_m, self.view.world_m);
                // Display samples only. Markers and work never use the
                // interpolated tint as a hit, area or completion signal.
                self.samples[i] = surface.frost_at(d).ok_or("missing E243 overview sample")?;
                let h = (terrain.ground_radius_m(d).ok_or("missing E242 elevation")?
                    - self.view.world_m) as f32;
                self.heights[i] = h;
                self.low = self.low.min(h);
                self.high = self.high.max(h);
            }
            self.sampled = to;
            return Ok(false);
        }
        let lake = terrain.settings().lake_level_m as f32;
        let budget = if self.view.detail.is_some() {
            LENS_ROWS
        } else {
            IMAGE_ROWS
        };
        let end = (self.row + budget).min(SIDE);
        for y in self.row..end {
            for x in 0..SIDE {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - Vec2::splat(C);
                let r = p.length();
                if r > R + 12. {
                    continue;
                }
                let mut color = if r > R {
                    PAPER
                } else if self.view.detail.is_some() {
                    let d = self.view.lens_direction(p);
                    let amount = surface.frost_at(d).ok_or("invalid E243 loupe direction")?;
                    if amount == 0 {
                        [144, 182, 133]
                    } else {
                        // Even a single non-zero scalar must remain distinct.
                        mix(
                            [61, 146, 164],
                            [243, 250, 242],
                            f32::from(amount) / f32::from(FULL_FROST),
                        )
                    }
                } else {
                    self.relief(p, lake)
                };
                // Fine paper stipple, independent of the frost mask.
                let grain = (x as u32 + SIDE as u32 * y as u32).wrapping_mul(0x9e3779b9);
                let grain = (grain ^ (grain >> 16)).wrapping_mul(0x7feb352d) >> 27;
                color = mix(
                    color,
                    if grain > 15 { PAPER } else { DARK },
                    (grain as f32 - 15.).abs() * 0.0025,
                );
                if (r - R).abs() < 2. {
                    color = mix(color, INK, 2. - (r - R).abs());
                }
                if (r - (R + 10.)).abs() < 1.6 {
                    color = mix(color, INK, 1.6 - (r - (R + 10.)).abs());
                }
                self.set(x, y, color, ((R + 12. - r) * 255.).clamp(0., 255.) as u8);
            }
        }
        self.row = end;
        if !self.ready() {
            return Ok(false);
        }
        if self.view.detail.is_none() {
            // Published local decor, not an iteration of the planetary graph.
            let mut forest = Vec::new();
            for entry in local.take(if self.view.remote { 0 } else { MAX_LOCAL_DECOR }) {
                match &entry.borrow().anchor {
                    DecorAnchor::Road(road) => {
                        let a = self.view.point(road.start);
                        let b = self.view.point(road.end);
                        let w = (road.half_width_m as f32 * R / self.view.window_m as f32)
                            .clamp(1.7, 12.);
                        self.line(a, b, w + 1., [159, 119, 78], false);
                        self.line(a, b, w, [245, 207, 146], false);
                        self.line(a, b, 0.65, [183, 135, 86], true);
                    }
                    DecorAnchor::Vegetation(v)
                        if matches!(
                            v.kind,
                            VegetationKind::Conifer
                                | VegetationKind::Birch
                                | VegetationKind::Broadleaf
                        ) =>
                    {
                        let at = self.view.point(v.direction);
                        if at.distance(Vec2::splat(C)) < R - 12.
                            && forest.len() < 30
                            && forest
                                .iter()
                                .all(|other: &(Vec2, bool)| other.0.distance_squared(at) > 400.)
                        {
                            forest.push((at, false));
                        }
                    }
                    DecorAnchor::Building(b) => {
                        let at = self.view.point(b.direction);
                        if at.distance(Vec2::splat(C)) < R - 12. {
                            forest.push((at, true));
                        }
                    }
                    _ => {}
                }
            }
            for (p, house) in forest {
                if house {
                    self.house(p);
                } else {
                    self.tree(p);
                }
            }
        }
        self.engrave();
        Ok(true)
    }
    fn relief(&self, p: Vec2, lake: f32) -> Ink {
        let uv = (p / (2. * R) + Vec2::splat(0.5)) * ((GRID - 1) as f32);
        let x = (uv.x as usize).min(GRID - 2);
        let y = (uv.y as usize).min(GRID - 2);
        let at = y * GRID + x;
        let t = uv - Vec2::new(x as f32, y as f32);
        let a = self.heights[at];
        let b = self.heights[at + 1];
        let c = self.heights[at + GRID];
        let d = self.heights[at + GRID + 1];
        let v = (a + (b - a) * t.x) * (1. - t.y) + (c + (d - c) * t.x) * t.y;
        let span = (self.high - self.low).max(0.1);
        let h = ((v - self.low) / span).clamp(0., 1.);
        let steps = 9.;
        let level = h * steps;
        let base = if v < lake {
            mix([91, 159, 165], [162, 216, 205], h)
        } else {
            mix([143, 189, 159], [242, 231, 173], level.floor() / steps)
        };
        let s = |i| f32::from(self.samples[i]) / f32::from(FULL_FROST);
        let frost = (s(at) * (1. - t.x) + s(at + 1) * t.x) * (1. - t.y)
            + (s(at + GRID) * (1. - t.x) + s(at + GRID + 1) * t.x) * t.y;
        let base = if v < lake {
            base
        } else {
            mix(
                base,
                mix([148, 192, 202], [235, 241, 222], level.floor() / steps),
                frost * 0.83,
            )
        };
        let shade = ((b - a + c - a) / span * 0.75).clamp(-0.15, 0.15);
        let shade_base = if shade < 0. {
            mix(base, DARK, -shade)
        } else {
            mix(base, PAPER, shade)
        };
        let gradient =
            Vec2::new(b - a, c - a).length() * steps / span * (GRID - 1) as f32 / (2. * R);
        let closest = (level - level.round()).abs();
        let ink = (1.1 - closest / gradient.max(0.0001)).clamp(0., 1.);
        if gradient < 1e-5 {
            shade_base
        } else {
            mix(shade_base, [61, 112, 96], 0.42 * ink)
        }
    }
    fn set(&mut self, x: usize, y: usize, color: Ink, alpha: u8) {
        let at = (y * SIDE + x) * 4;
        self.pixels[at..at + 3].copy_from_slice(&color);
        self.pixels[at + 3] = alpha;
    }
    fn put(&mut self, x: i32, y: i32, color: Ink, alpha: f32) {
        if x < 0 || y < 0 || x >= SIDE as i32 || y >= SIDE as i32 || alpha <= 0. {
            return;
        }
        let at = (y as usize * SIDE + x as usize) * 4;
        let old = [self.pixels[at], self.pixels[at + 1], self.pixels[at + 2]];
        let rgb = mix(old, color, alpha);
        self.pixels[at..at + 3].copy_from_slice(&rgb);
        self.pixels[at + 3] = self.pixels[at + 3].max((alpha * 255.) as u8);
    }
    fn disc(&mut self, p: Vec2, r: f32, c: Ink) {
        let radius = r.ceil() as i32 + 1;
        for y in -radius..=radius {
            for x in -radius..=radius {
                let x = p.x.round() as i32 + x;
                let y = p.y.round() as i32 + y;
                let d = Vec2::new(x as f32 + 0.5, y as f32 + 0.5).distance(p);
                self.put(x, y, c, (r + 0.5 - d).clamp(0., 1.));
            }
        }
    }
    fn line(&mut self, a: Vec2, b: Vec2, w: f32, col: Ink, dash: bool) {
        let delta = b - a;
        let len = delta.length();
        if len <= 0. || !len.is_finite() {
            return;
        }
        let along = delta / len;
        let foot = (Vec2::splat(C) - a).dot(along);
        let side = (a + along * foot).distance(Vec2::splat(C));
        let end = R - w - 1.;
        if side >= end {
            return;
        }
        let half = (end * end - side * side).sqrt();
        let lo = (foot - half).max(0.);
        let hi = (foot + half).min(len);
        if hi < lo {
            return;
        }
        // One antialiased pixel evaluation per covered texel, instead of
        // repeated full brush discs on long wide roads. Scan along the
        // dominant axis so the cost is O(length*width + width²).
        let vertical = along.y.abs() > along.x.abs();
        let vector = |v: Vec2| if vertical { Vec2::new(v.y, v.x) } else { v };
        let p = vector(a + along * lo);
        let q = vector(a + along * hi);
        let axis = vector(along);
        let half = (w + 1.) / axis.x.abs();
        let start = (p.x.min(q.x) - w - 1.).max(0.) as i32;
        let end = (p.x.max(q.x) + w + 1.).min((SIDE - 1) as f32) as i32;
        for x in start..=end {
            let u = x as f32 + 0.5;
            let v = p.y + (u - p.x) * axis.y / axis.x;
            let first = (v - half).max(0.) as i32;
            let last = (v + half).min((SIDE - 1) as f32) as i32;
            for y in first..=last {
                let s = Vec2::new(u, y as f32 + 0.5) - p;
                let t = s.dot(axis).clamp(0., hi - lo);
                let mut dist = s.distance(axis * t);
                if dash {
                    let pos = (t + lo).rem_euclid(16.);
                    let gap = (pos - 8.).min(16. - pos).max(0.);
                    if gap > 0. {
                        dist = dist.hypot(gap);
                    }
                }
                let (x, y) = if vertical { (y, x) } else { (x, y) };
                self.put(x, y, col, (w + 0.5 - dist).clamp(0., 1.));
            }
        }
    }
    fn tree(&mut self, p: Vec2) {
        self.line(p, p + Vec2::Y * 7., 1., INK, false);
        for i in 0..2 {
            let tip = p - Vec2::Y * (8. - i as f32 * 4.);
            for j in 0..7 {
                let w = 0.65 * j as f32;
                self.line(
                    tip + Vec2::new(-w, j as f32),
                    tip + Vec2::new(w + 0.5, j as f32),
                    0.85,
                    if j == 6 { INK } else { [69, 126, 97] },
                    false,
                );
            }
        }
    }
    fn house(&mut self, p: Vec2) {
        for i in 0..10 {
            let a = p + Vec2::new(-6., i as f32 - 4.);
            self.line(
                a,
                a + Vec2::X * 12.,
                0.9,
                if i == 9 { INK } else { PAPER },
                false,
            );
        }
        for i in 0..8 {
            let a = p + Vec2::new(-i as f32, i as f32 - 9.);
            self.line(a, a + Vec2::X * 2. * i as f32, 1., RUST, false);
        }
        self.line(p + Vec2::Y * 2., p + Vec2::Y * 5., 1.5, INK, false);
    }
    fn engrave(&mut self) {
        let center = Vec2::splat(C);
        for i in 0..120 {
            let a = std::f32::consts::TAU * i as f32 / 120.;
            let d = Vec2::new(a.sin(), -a.cos());
            let major = i % 10 == 0;
            for k in 0..if major { 14 } else { 6 } {
                self.disc(
                    center + d * (R + 8. - 0.5 * k as f32),
                    if major { 1.35 } else { 0.85 },
                    if i == 0 { RUST } else { INK },
                );
            }
        }
        for r in [0.5, 0.75] {
            for i in 0..120 {
                let a = std::f32::consts::TAU * i as f32 / 120.;
                self.disc(
                    center + Vec2::new(a.sin(), -a.cos()) * R * r,
                    0.9,
                    [84, 131, 110],
                );
            }
        }
    }
    /// Routes are a separate layer. A fresh copy is made only when the user
    /// requests a different preview. It cannot change terrain or frost.
    pub fn compose(&mut self, path: &[DVec3]) -> Vec<u8> {
        let center = Vec2::splat(C);
        let base = self.pixels.clone();
        if self.view.detail.is_none() && !self.view.remote {
            for edge in path.windows(2) {
                let a = self.view.point(edge[0]);
                let b = self.view.point(edge[1]);
                self.line(a, b, 4.6, PAPER, false);
                self.line(a, b, 2.7, RUST, true);
            }
            for dy in -11i32..=9 {
                let w = (dy + 12) as f32 * 0.43;
                for x in -(w as i32)..=(w as i32) {
                    if dy > 5 && x.abs() < dy - 5 {
                        continue;
                    }
                    self.put(
                        C as i32 + x,
                        C as i32 + dy,
                        if x.abs() as f32 + 1.6 > w || dy >= 8 {
                            DARK
                        } else {
                            PAPER
                        },
                        1.,
                    );
                }
            }
        } else {
            for axis in [Vec2::X, Vec2::Y, -Vec2::X, -Vec2::Y] {
                self.line(center + axis * 11., center + axis * 25., 2., PAPER, false);
                self.line(center + axis * 11., center + axis * 25., 1.2, RUST, false);
            }
        }
        std::mem::replace(&mut self.pixels, base)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::thaw::{FINE_FACE_RESOLUTION, FrostFace};

    fn rendered(view: View, terrain: &ForestTerrain, surface: &FrostSurface) -> (Chart, usize) {
        let mut c = Chart::new(view);
        let mut steps = 0;
        while !c.ready() {
            let (a, b) = (c.sampled, c.row);
            let fresh = c
                .step(terrain, surface, std::iter::empty::<&DecorResident>())
                .unwrap();
            assert_eq!(fresh, c.ready());
            assert!(c.sampled - a <= SAMPLE_BUDGET);
            assert!(
                c.row - b
                    <= if view.detail.is_none() {
                        IMAGE_ROWS
                    } else {
                        LENS_ROWS
                    }
            );
            steps += 1;
            assert!(steps < 100);
        }
        assert!(
            !c.step(terrain, surface, std::iter::empty::<&DecorResident>())
                .unwrap()
        );
        (c, steps)
    }

    #[test]
    fn exact_loupe_distinguishes_one_scalar_from_zero_at_a_seam() {
        let terrain = ForestTerrain::new(42, 2_000.).unwrap();
        let mut f = FrostSurface::new_compact(terrain.radius_m(), FINE_FACE_RESOLUTION).unwrap();
        let edge = FINE_FACE_RESOLUTION - 1;
        let cell = FrostCell {
            face: FrostFace::NegZ,
            x: edge,
            y: edge,
        };
        let d = f.cell_direction(cell).unwrap();
        let p = MapPlayerPose::new(d, d.any_orthonormal_vector()).unwrap();
        let at = 4 * ((SIDE / 2) * SIDE + SIDE / 2);
        let radius = 0.01 * f.radius_m() / f64::from(FINE_FACE_RESOLUTION);
        let hit = f.apply_disc(d, radius, FULL_FROST - 1).unwrap();
        assert_eq!(hit.changed_cells, 1);
        assert_eq!(f.frost_cell(cell), Some(1));
        let z = View::new(p, 32., &f, Some((cell, 1))).unwrap();
        let (mut thin, frames) = rendered(z, &terrain, &f);
        assert_eq!(frames, SIDE.div_ceil(LENS_ROWS));
        let still = thin.compose(&[]);
        assert!(still[at + 2] > still[at + 1]);
        assert_eq!(f.frost_cell(cell), Some(1));
        f.apply_disc(d, radius, 1).unwrap();
        assert_eq!(f.frost_cell(cell), Some(0));
        let (mut clear, _) = rendered(
            View::new(p, 32., &f, Some((cell, 2))).unwrap(),
            &terrain,
            &f,
        );
        let bare = clear.compose(&[]);
        assert!(bare[at + 1] > bare[at + 2]);
        assert_ne!(still, bare);
    }

    #[test]
    fn planning_only_recomposes_the_route_and_never_tints_a_frost_cell() {
        let terrain = ForestTerrain::new(42, 2_000.).unwrap();
        let f = FrostSurface::new_compact(terrain.radius_m(), FINE_FACE_RESOLUTION).unwrap();
        let pose = MapPlayerPose::new(DVec3::Y, DVec3::Z).unwrap();
        let v = View::new(pose, 32., &f, None).unwrap();
        assert!(v.contains(pose.direction));
        assert!(v.point(pose.direction).distance(Vec2::splat(C)) < 0.01);
        let (mut chart, steps) = rendered(v, &terrain, &f);
        assert_eq!(
            steps,
            (GRID * GRID).div_ceil(SAMPLE_BUDGET) + SIDE.div_ceil(IMAGE_ROWS)
        );
        let base = chart.compose(&[]);
        let other = direction(pose, DVec2::new(8., -10.), terrain.radius_m());
        let next = direction(pose, DVec2::new(-7., -11.), terrain.radius_m());
        let marked = chart.compose(&[pose.direction, other, next]);
        assert!(base.iter().zip(marked).filter(|(a, b)| **a != *b).count() > 400);
        assert_eq!(chart.compose(&[]), base);
        assert_eq!(f.stored_tiles(), 0);
    }
}
