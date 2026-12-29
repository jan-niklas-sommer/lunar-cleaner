//! E251 visual-only, bounded wetness of confirmed, newly clear frost cells.
//! The caller owns the canonical frost receipt. No gameplay or weather state.
use bevy::{
    asset::RenderAssetUsages,
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::collections::BTreeMap;

const MAX_TILES: usize = 64;
const CELL_CAPACITY: usize = 256;
const WIDTH: usize = 66; // two metadata pixels, 64 packed cell pixels
const HEIGHT: usize = MAX_TILES + 1;
const DRY_SECONDS: f64 = 8.;
const UPLOAD_INTERVAL: f64 = 0.125;
const NEVER: f64 = f64::NEG_INFINITY;

type TileKey = (u8, u32, u32); // canonical face, tile X, tile Y
struct WetTile {
    born: [f64; CELL_CAPACITY],
}
impl Default for WetTile {
    fn default() -> Self {
        Self { born: [NEVER; CELL_CAPACITY] }
    }
}

/// Presentation cache only. World/session entry and replacement must clear it.
/// Canonical receipt cells remain at the same cube-chart position regardless
/// of the current render origin, terrain chunk or mesh LOD.
#[derive(Resource, Default)]
pub struct MeltWetness {
    profile: Option<(u64, u32)>,
    tiles: BTreeMap<TileKey, WetTile>,
    clock_s: f64,
    since_upload: f64,
    dirty: bool,
}
impl MeltWetness {
    /// Limit per accepted receipt: late/huge strokes may show a conservative
    /// subset of wet cells, never expand beyond any witnessed thaw.
    pub const MAX_RECEIPT_TILES: usize = 64;

    pub fn clear(&mut self) {
        self.profile = None;
        self.tiles.clear();
        self.clock_s = 0.;
        self.dirty = true;
        self.since_upload = UPLOAD_INTERVAL;
    }

    /// Pass ONLY a tile from an already accepted positive ThawDelta, exactly
    /// once, with its matching immutable BeforeTiles witness. The lightweight
    /// interface is also usable by the independent terrain/decor examples,
    /// which intentionally do not own a FrostSurface.
    /// Face numbers follow FrostFace's canonical 0..5 order. A None 'after'
    /// is an actual Clear tile; Some is the Mixed row-major scalar grid.
    /// Returns true if at least one visual cell was admitted, false for a
    /// miss, partial-only thaw, invalid witness, repeated wet cell or budget.
    pub fn notice_tile(
        &mut self,
        radius_m: f64,
        face_resolution: u32,
        face: u8,
        tile_x: u32,
        tile_y: u32,
        after: Option<&[u8]>,
        mut before: impl FnMut(u32, u32) -> Option<u8>,
    ) -> bool {
        if !radius_m.is_finite() || radius_m <= 0. || !face_resolution.is_power_of_two()
            || face_resolution > 262_144 || face >= 6
        {
            return false;
        }
        let edge = face_resolution.min(16);
        let limit = face_resolution / edge;
        let size = (edge * edge) as usize;
        if tile_x >= limit || tile_y >= limit || after.is_some_and(|v| v.len() != size) {
            return false;
        }
        let identity = (radius_m.to_bits(), face_resolution);
        if self.profile.is_some_and(|old| old != identity) {
            return false;
        }
        let mut cleared = [false; CELL_CAPACITY];
        for i in 0..size {
            let x = tile_x * edge + i as u32 % edge;
            let y = tile_y * edge + i as u32 / edge;
            let Some(old) = before(x, y) else { return false; };
            let next = after.map_or(0, |v| v[i]);
            if next > old {
                return false;
            }
            // Partial frost remains an opaque real geometric layer. Never
            // color a whole cell wet based on merely lowering its scalar.
            cleared[i] = old > 0 && next == 0;
        }
        if !cleared.iter().any(|&v| v) { return false; }
        let key = (face, tile_x, tile_y);
        // Keep existing wet regions until dry instead of evicting visible
        // patches/popping under a large vehicle stroke.
        if self.tiles.len() >= MAX_TILES && !self.tiles.contains_key(&key) { return false; }
        self.profile = Some(identity);
        let tile = self.tiles.entry(key).or_default();
        let mut added = false;
        for (i, take) in cleared.into_iter().enumerate() {
            if take && !tile.born[i].is_finite() {
                tile.born[i] = self.clock_s;
                added = true;
            }
        }
        self.dirty |= added;
        added
    }

    /// Only upload a tiny atlas when there are fresh marks or quantized drying
    /// to publish. Empty/dry worlds incur no allocation or texture uploads.
    pub(crate) fn advance(&mut self, dt: f64) -> Option<Vec<u8>> {
        if !dt.is_finite() || dt < 0. { return None; }
        self.clock_s += dt;
        self.since_upload += dt;
        if (!self.dirty && self.tiles.is_empty()) || self.since_upload < UPLOAD_INTERVAL {
            return None;
        }
        self.since_upload = 0.;
        self.dirty = false;
        let now = self.clock_s;
        self.tiles.retain(|_, tile| {
            for born in &mut tile.born {
                if now - *born >= DRY_SECONDS { *born = NEVER; }
            }
            tile.born.iter().any(|v| v.is_finite())
        });
        let mut bytes = vec![0; WIDTH * HEIGHT * 4];
        let Some((_, resolution)) = self.profile else { return Some(bytes); };
        let edge = resolution.min(16) as usize;
        put(&mut bytes, 0, 0, [resolution.trailing_zeros() as u8, self.tiles.len() as u8, edge as u8, 0]);
        // Per-face tile bounds let distant dry pixels skip the binary search.
        let mut bounds = [(u16::MAX, u16::MAX, 0u16, 0u16); 6];
        for (slot, (&(face, x, y), tile)) in self.tiles.iter().enumerate() {
            let row = slot + 1;
            let (x, y) = (x as u16, y as u16);
            let xb = x.to_le_bytes();
            let yb = y.to_le_bytes();
            put(&mut bytes, 0, row, [face, xb[0], xb[1], yb[0]]);
            put(&mut bytes, 1, row, [yb[1], 0, 0, 0]);
            let (min_x, min_y, max_x, max_y) = &mut bounds[face as usize];
            *min_x = (*min_x).min(x);
            *min_y = (*min_y).min(y);
            *max_x = (*max_x).max(x);
            *max_y = (*max_y).max(y);
            for i in 0..edge*edge {
                let fraction = (1. - (now - tile.born[i]) / DRY_SECONDS).clamp(0., 1.);
                let offset = (row * WIDTH + 2 + i / 4) * 4 + i % 4;
                bytes[offset] = (fraction * 255.).round() as u8;
            }
        }
        for (face, (min_x, min_y, max_x, max_y)) in bounds.into_iter().enumerate() {
            put_bounds(&mut bytes, 1 + face*2, min_x, min_y);
            put_bounds(&mut bytes, 2 + face*2, max_x, max_y);
        }
        Some(bytes)
    }
}

fn put(out: &mut [u8], x: usize, y: usize, pixel: [u8; 4]) {
    let i = (y * WIDTH + x) * 4;
    out[i..i+4].copy_from_slice(&pixel);
}
fn put_bounds(out: &mut [u8], col: usize, x: u16, y: u16) {
    let x = x.to_le_bytes();
    let y = y.to_le_bytes();
    put(out, col, 0, [x[0], x[1], y[0], y[1]]);
}
pub(crate) fn empty_atlas() -> Image {
    let mut image = Image::new_fill(
        Extent3d { width: WIDTH as u32, height: HEIGHT as u32, depth_or_array_layers: 1 },
        TextureDimension::D2, &[0; 4], TextureFormat::Rgba8Unorm,
        RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.label = Some("E251_confirmed_melt_wetness");
    image.sampler = ImageSampler::nearest();
    image
}
