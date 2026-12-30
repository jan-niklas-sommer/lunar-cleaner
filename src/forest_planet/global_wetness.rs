//! E251 visual-only, bounded wetness of confirmed, newly clear frost cells.
//! The caller owns the canonical frost receipt. No gameplay or weather state.
use bevy::{
    asset::{AssetId,RenderAssetUsages},
    image::ImageSampler,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use std::collections::BTreeMap;

const MAX_TILES: usize = 64;
// The two u16 metadata coordinates represent tile indices 0..65535.
// This visual module is shared by isolated examples without crate::thaw.
const MAX_ATLAS_FACE_RESOLUTION: u32 = 16 * (u16::MAX as u32 + 1);
const CELL_CAPACITY: usize = 256;
const WIDTH: usize = 66; // two metadata pixels, 64 packed cell pixels
const HEIGHT: usize = MAX_TILES + 1;
const DRY_SECONDS: f64 = 8.;
const UPLOAD_INTERVAL: f64 = 0.125;
const NEVER: f64 = f64::NEG_INFINITY;

type TileKey = (u8, u32, u32); // canonical face, tile X, tile Y
/// The actual MAIN/RENDER image upload, not a pending newly-thawed cell.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct Publication {image:AssetId<Image>,identity:(u64,u32),serial:u64}
pub(crate) struct PublishedWetTile<'a> {
    pub face:u8,pub x:u32,pub y:u32,pub cells:&'a [u8],
}
pub(crate) struct PublishedWetAtlas<'a> {
    pub serial:u64,pub resolution:u32,pub edge:u32,pub bytes:&'a [u8],
    pub tiles:Vec<PublishedWetTile<'a>>,
}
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
    publication_serial:u64,
    publication:Option<Publication>,
}
impl MeltWetness {
    /// Limit per accepted receipt: late/huge strokes may show a conservative
    /// subset of wet cells, never expand beyond any witnessed thaw.
    pub const MAX_RECEIPT_TILES: usize = 64;

    pub fn clear(&mut self) {
        self.profile = None;
        self.publication=None;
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
            || face_resolution > MAX_ATLAS_FACE_RESOLUTION || face >= 6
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

    /// Called only after the actual existing Image.data replacement succeeded.
    /// No new image or authority is owned by this read frontier.
    pub(crate) fn note_published(&mut self,image:AssetId<Image>) {
        let Some(serial)=self.publication_serial.checked_add(1)else{
            self.publication=None;return;
        };
        self.publication_serial=serial;
        self.publication=self.profile.map(|identity|Publication{image,identity,serial});
    }

    /// Exact uploaded atlas cells of the currently selected surface. The
    /// caller cannot use a pending CPU receipt, stale world or dry tile as
    /// proof of a renderable wet patch. This read is bounded by the original
    /// 64 rows and 16*16 bytes per row; no frost/world scan.
    pub(crate) fn published_atlas<'a>(&self,id:AssetId<Image>,image:&'a Image,
        radius:f64,resolution:u32)->Option<PublishedWetAtlas<'a>> {
        let publication=self.publication?;
        let identity=(radius.to_bits(),resolution);
        if publication.image!=id||publication.identity!=identity||self.profile!=Some(identity)
            ||!radius.is_finite()||radius<=0.||!resolution.is_power_of_two()||resolution>MAX_ATLAS_FACE_RESOLUTION
        {return None;}
        let d=&image.texture_descriptor;
        if d.format!=TextureFormat::Rgba8Unorm||d.dimension!=TextureDimension::D2
            ||d.size.width!=WIDTH as u32||d.size.height!=HEIGHT as u32||d.size.depth_or_array_layers!=1
            ||d.mip_level_count!=1||d.sample_count!=1{return None;}
        let bytes=image.data.as_deref()?;
        if bytes.len()!=WIDTH*HEIGHT*4{return None;}
        let count=usize::from(bytes[1]);let edge=resolution.min(16);
        if count==0||count>MAX_TILES||bytes[0]!=resolution.trailing_zeros()as u8
            ||u32::from(bytes[2])!=edge||bytes[3]!=0{return None;}
        let limit=resolution/edge;
        let mut tiles=Vec::with_capacity(count);
        let mut bounds=[(u16::MAX,u16::MAX,0u16,0u16);6];
        let mut previous=None;
        for row in 1..=count{
            let at=row*WIDTH*4;
            let face=bytes[at];
            let x=u32::from(u16::from_le_bytes([bytes[at+1],bytes[at+2]]));
            let y=u32::from(u16::from_le_bytes([bytes[at+3],bytes[at+4]]));
            let key=(face,x,y);
            if face>=6||x>=limit||y>=limit||previous.is_some_and(|p|p>=key)
                ||bytes[at+5..at+8]!=[0,0,0]{return None;}
            previous=Some(key);
            let current=self.tiles.get(&key)?;
            let cells=&bytes[at+8..at+8+(edge*edge)as usize];
            // Every nonzero uploaded byte must still have its real born
            // witness. Quantized dying values remain exactly as uploaded.
            if cells.iter().zip(current.born.iter()).any(|(&v,&b)|v>0&&!b.is_finite()){return None;}
            let bounds=&mut bounds[usize::from(face)];
            bounds.0=bounds.0.min(x as u16);bounds.1=bounds.1.min(y as u16);
            bounds.2=bounds.2.max(x as u16);bounds.3=bounds.3.max(y as u16);
            if cells.iter().any(|&v|v>0){tiles.push(PublishedWetTile{face,x,y,cells});}
        }
        // Verify the exact early-outs used by the shared wet shader, too.
        for (face,(min_x,min_y,max_x,max_y)) in bounds.into_iter().enumerate(){
            let at=(1+face*2)*4;
            let [a,b]=min_x.to_le_bytes();let[c,d]=min_y.to_le_bytes();
            let [e,f]=max_x.to_le_bytes();let[g,h]=max_y.to_le_bytes();
            if bytes[at..at+4]!=[a,b,c,d]||bytes[at+4..at+8]!=[e,f,g,h]{return None;}
        }
        (!tiles.is_empty()).then_some(PublishedWetAtlas{serial:publication.serial,resolution,edge,bytes,tiles})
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_chart_final_tile_uses_full_u16_without_wrapping_or_aliasing() {
        let mut wet=MeltWetness::default();
        let r=MAX_ATLAS_FACE_RESOLUTION;
        assert!(wet.notice_tile(6250.,r,5,65535,65535,None,|x,y| {
            assert!((r-16..r).contains(&x)&&(r-16..r).contains(&y));
            Some(255)
        }));
        assert!(!wet.notice_tile(6250.,r,5,65536,65535,None,|_,_| Some(255)));
        assert!(!wet.notice_tile(2000.,262144,0,0,0,None,|_,_| Some(255)));
        let atlas=wet.advance(UPLOAD_INTERVAL).unwrap();
        assert_eq!(&atlas[..4], &[20,1,16,0]);
        let row=WIDTH*4;
        assert_eq!(&atlas[row..row+8], &[5,255,255,255,255,0,0,0]);
        let bounds=(1+5*2)*4;
        assert_eq!(&atlas[bounds..bounds+8], &[255;8]);
        assert!(atlas[row+8..row+8+CELL_CAPACITY].iter().all(|&b| b>0));
    }
}
