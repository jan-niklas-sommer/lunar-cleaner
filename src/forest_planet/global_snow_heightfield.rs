//! Bounded exact canonical snow-mask projection for a static Earth patch.
//! No terrain regeneration, refrosting, progress calculation or payment.
use crate::{
    preview_streaming_mesh::{ChunkGeometry, ChunkMeshSpec, LocalFrame, SurfaceMeshData},
    streaming::{ChunkEdge, ChunkGrid},
    thaw::{ClearSquare, FULL_FROST, FrostCell, FrostFace, FrostSurface, FrostTileKey, FrostTileState},
};
use bevy::{
    math::{DVec2, DVec3, Vec3},
    prelude::Mesh,
};
use std::{collections::{BTreeMap, BTreeSet}, sync::{Arc, OnceLock}};

pub const SNOW_HEIGHTFIELD_MAX_DIMENSION: u32 = 8192;
pub const SNOW_HEIGHTFIELD_PAIR_MAX_BYTES: usize = 64 * 1024 * 1024;
pub const SNOW_HEIGHTFIELD_DIRTY_BLOCK: u32 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SnowHeightfieldRect {
    pub face: FrostFace,
    pub x0: u32,
    pub y0: u32,
    pub width: u32,
    pub height: u32,
}
impl SnowHeightfieldRect {
    /// ChunkGrid and FrostFace have different face orientations. Integer
    /// rational bounds include every intersecting canonical cell, even when
    /// a source edge falls strictly inside a cell (e.g. grid_side=56).
    pub fn for_chunk(spec: ChunkMeshSpec, n: u32) -> Result<Self, String> {
        let rect = Self::canonical_chunk(spec, n)?;
        rect.validate(n)?;
        Ok(rect)
    }
    /// Geometry bounds, not a promise of a dense GPU allocation.
    pub fn canonical_chunk(spec: ChunkMeshSpec, n: u32) -> Result<Self, String> {
        if n == 0 { return Err("empty frost chart".into()); }
        let grid = ChunkGrid::new(spec.grid_side).map_err(str::to_owned)?;
        spec.validate(grid).map_err(str::to_owned)?;
        let (face, u, v) = grid.cell_coords(spec.id).ok_or("invalid chunk")?;
        let face = FrostFace::ALL[face as usize];
        let last = grid.side() - 1;
        let (x, y) = match face {
            FrostFace::PosX => (last - v, u),
            FrostFace::NegX => (v, u),
            FrostFace::PosY => (u, last - v),
            FrostFace::NegY | FrostFace::PosZ => (u, v),
            FrostFace::NegZ => (last - u, v),
        };
        let side = u64::from(grid.side());
        let bin = |i: u16| {
            (
                (u64::from(i) * u64::from(n) / side) as u32,
                ((u64::from(i) + 1) * u64::from(n)).div_ceil(side) as u32,
            )
        };
        let (x0, x1) = bin(x);
        let (y0, y1) = bin(y);
        let rect = Self {
            face,
            x0,
            y0,
            width: x1 - x0,
            height: y1 - y0,
        };
        Ok(rect)
    }
    pub fn texture_dimensions(self) -> [u32; 2] {
        [self.width.saturating_add(2), self.height.saturating_add(2)]
    }
    pub fn byte_len(self) -> Result<usize, String> {
        let w = self
            .width
            .checked_add(2)
            .ok_or("heightfield width overflow")?;
        let h = self
            .height
            .checked_add(2)
            .ok_or("heightfield height overflow")?;
        if w > SNOW_HEIGHTFIELD_MAX_DIMENSION || h > SNOW_HEIGHTFIELD_MAX_DIMENSION {
            return Err("heightfield dimension exceeds bounded pilot".into());
        }
        let bytes = (w as usize)
            .checked_mul(h as usize)
            .ok_or("heightfield byte overflow")?;
        if bytes > SNOW_HEIGHTFIELD_PAIR_MAX_BYTES {
            return Err("heightfield byte cap".into());
        }
        Ok(bytes)
    }
    fn validate(self, n: u32) -> Result<(), String> {
        if self.width == 0
            || self.height == 0
            || self.x0.checked_add(self.width).is_none_or(|x| x > n)
            || self.y0.checked_add(self.height).is_none_or(|y| y > n)
        {
            return Err("invalid canonical page bounds".into());
        }
        self.byte_len()?;
        Ok(())
    }
    fn contains(self, c: FrostCell) -> bool {
        c.face == self.face
            && c.x >= self.x0
            && c.x < self.x0 + self.width
            && c.y >= self.y0
            && c.y < self.y0 + self.height
    }
}

// Compact per-tile sign classification from actual canonical bytes. A mixed
// tile with no zeros is uniformly positive for contour purposes only; its
// exact scalar thickness still comes exclusively from the texture.
#[derive(Clone, Debug)]
struct TileSigns {
    edge: u32,
    tx0: u32,
    ty0: u32,
    width: u32,
    height: u32,
    signs: Vec<u8>,
}
impl TileSigns {
    fn classify(frost: &FrostSurface, k: FrostTileKey) -> Result<u8, String> {
        match frost.tile_state(k).ok_or("unavailable contour sign tile")? {
            None => Ok(1),
            Some(FrostTileState::Clear) => Ok(0),
            Some(FrostTileState::Mixed(bytes)) => {
                Ok(if bytes.iter().all(|&b| b > 0) { 1 } else { 2 })
            }
        }
    }
    fn build(rect: SnowHeightfieldRect, frost: &FrostSurface) -> Result<Self, String> {
        let edge = frost.tile_edge();
        let (tx0, ty0) = (rect.x0 / edge, rect.y0 / edge);
        let width = (rect.x0 + rect.width - 1) / edge - tx0 + 1;
        let height = (rect.y0 + rect.height - 1) / edge - ty0 + 1;
        let mut signs = Vec::with_capacity((width * height) as usize);
        for y in ty0..ty0 + height {
            for x in tx0..tx0 + width {
                signs.push(Self::classify(
                    frost,
                    FrostTileKey {
                        face: rect.face,
                        x,
                        y,
                    },
                )?);
            }
        }
        Ok(Self {
            edge,
            tx0,
            ty0,
            width,
            height,
            signs,
        })
    }
    // Known-pristine bytes need no per-tile store lookup. The authoritative
    // compact subtree walk populated precisely the potentially changed leaves.
    fn build_indexed(rect:SnowHeightfieldRect,frost:&FrostSurface,keys:&BTreeSet<FrostTileKey>)->Result<Self,String>{
        let edge=frost.tile_edge();let tx0=rect.x0/edge;let ty0=rect.y0/edge;
        let width=(rect.x0+rect.width-1)/edge-tx0+1;
        let height=(rect.y0+rect.height-1)/edge-ty0+1;
        let mut out=Self{edge,tx0,ty0,width,height,signs:vec![1;(width*height) as usize]};
        for k in keys{out.refresh(rect,frost,*k)?;}
        Ok(out)
    }
    fn index(&self, x: u32, y: u32) -> Option<usize> {
        let (x, y) = (x.checked_sub(self.tx0)?, y.checked_sub(self.ty0)?);
        (x < self.width && y < self.height).then_some((y * self.width + x) as usize)
    }
    fn get(&self, x: u32, y: u32) -> Option<u8> {
        self.index(x, y).map(|i| self.signs[i])
    }
    fn refresh(
        &mut self,
        rect: SnowHeightfieldRect,
        frost: &FrostSurface,
        key: FrostTileKey,
    ) -> Result<(), String> {
        if key.face == rect.face {
            if let Some(i) = self.index(key.x, key.y) {
                self.signs[i] = Self::classify(frost, key)?;
            }
        }
        Ok(())
    }
}

/// Output-sensitive cold load. A compact full/partial Morton interval query
/// rejects whole pristine subtrees. No global sparse-map snapshot and no
/// absolute-world dense texture. A cap failure aborts before further expansion.
fn visit_live_atlas_tiles(rect:SnowHeightfieldRect,frost:&FrostSurface,mut leaf:impl FnMut(FrostTileKey)->Result<(),String>)->Result<(),String>{
    let edge=frost.tile_edge();
    let side=frost.face_resolution()/edge;
    if !side.is_power_of_two() || !frost.is_compact(){return Err("virtual snow page requires canonical compact tile index".into());}
    let lo=[rect.x0/edge,rect.y0/edge];
    let hi=[(rect.x0+rect.width-1)/edge+1,(rect.y0+rect.height-1)/edge+1];
    let mut stack=vec![ClearSquare{face:rect.face,x:0,y:0,span:side}];
    while let Some(q)=stack.pop(){
        if q.x>=hi[0]||q.y>=hi[1]||q.x+q.span<=lo[0]||q.y+q.span<=lo[1]{continue;}
        if !frost.nonpristine_square(q).ok_or("invalid canonical cold snow subtree")?{continue;}
        if q.span==1{leaf(FrostTileKey{face:q.face,x:q.x,y:q.y})?;continue;}
        let h=q.span/2;
        for (dx,dy) in [(h,h),(0,h),(h,0),(0,0)] { stack.push(ClearSquare{x:q.x+dx,y:q.y+dy,span:h,..q}); }
    }
    Ok(())
}

// Flat R8 virtual page table + exact R8 payload share ONE binding and one
// revision fence. Two little-endian table bytes map 64x64 logical texels to a
// 1-based physical slot. 0 is an authenticated pristine region (not missing
// data); allocations never alias/evict live state. Discard candidate on cap.
pub const FROST_ATLAS_SIDE:u32=2048;
const VIRTUAL_TILE:u32=64;
const ATLAS_COLUMNS:u32=FROST_ATLAS_SIDE/VIRTUAL_TILE;
const ATLAS_CAPACITY:u32=ATLAS_COLUMNS*(ATLAS_COLUMNS-1);
#[derive(Clone,Debug)]
struct FrostAtlas { cols:u32, width:u32, height:u32, next:u32 }
impl FrostAtlas {
    fn empty(rect:SnowHeightfieldRect)->Result<(Self,Vec<u8>),String>{
        if rect.width.max(rect.height)>16_382{return Err("virtual frost chart exceeds f32 precision/table axis budget".into());}
        let [w,h]=rect.texture_dimensions();let cols=w.div_ceil(VIRTUAL_TILE);
        let entries=u64::from(cols)*u64::from(h.div_ceil(VIRTUAL_TILE));
        if rect.width==0||rect.height==0||entries*2>u64::from(FROST_ATLAS_SIDE*VIRTUAL_TILE){
            return Err("virtual snow page table budget".into());
        }
        let mut bytes=vec![FULL_FROST;(FROST_ATLAS_SIDE*FROST_ATLAS_SIDE) as usize];
        bytes[..(FROST_ATLAS_SIDE*VIRTUAL_TILE) as usize].fill(0);
        Ok((Self{cols,width:w,height:h,next:1},bytes))
    }
    fn header(&self,x:u32,y:u32)->Option<usize>{
        if x>=self.width||y>=self.height{return None;}
        Some((((y/VIRTUAL_TILE)*self.cols+x/VIRTUAL_TILE)*2) as usize)
    }
    fn addr(slot:u32,x:u32,y:u32)->(u32,u32){
        let s=slot-1;
        ((s%ATLAS_COLUMNS)*VIRTUAL_TILE+x%VIRTUAL_TILE,
         (1+s/ATLAS_COLUMNS)*VIRTUAL_TILE+y%VIRTUAL_TILE)
    }
    fn read(&self,data:&[u8],x:u32,y:u32)->Option<u8>{
        let at=self.header(x,y)?;
        let slot=u32::from(u16::from_le_bytes([*data.get(at)?,*data.get(at+1)?]));
        if slot==0{return Some(FULL_FROST);}
        if slot>=self.next{return None;}
        let (x,y)=Self::addr(slot,x,y);data.get((y*FROST_ATLAS_SIDE+x) as usize).copied()
    }
    fn write(&mut self,bytes:&mut[u8],x:u32,y:u32,value:u8,mut mark:impl FnMut(SnowHeightfieldUpload))->Result<(),String>{
        let at=self.header(x,y).ok_or("virtual frost coordinate")?;
        let mut slot=u32::from(u16::from_le_bytes([bytes[at],bytes[at+1]]));
        if slot==0{
            if value==FULL_FROST{return Ok(());}
            if self.next>ATLAS_CAPACITY{return Err("virtual snow page residency cap".into());}
            slot=self.next;self.next+=1;
            bytes[at..at+2].copy_from_slice(&(slot as u16).to_le_bytes());
            mark(SnowHeightfieldUpload{x:at as u32%FROST_ATLAS_SIDE,y:at as u32/FROST_ATLAS_SIDE,width:2,height:1});
        }
        let (px,py)=Self::addr(slot,x,y);let dst=&mut bytes[(py*FROST_ATLAS_SIDE+px) as usize];
        if *dst!=value{
            *dst=value;mark(SnowHeightfieldUpload{x:px,y:py,width:1,height:1});
        }
        Ok(())
    }
    fn copy_tile(&mut self,bytes:&mut[u8],r:SnowHeightfieldRect,f:&FrostSurface,k:FrostTileKey,mut mark:impl FnMut(SnowHeightfieldUpload))->Result<(),String>{
        if k.face!=r.face{return Ok(());}
        let e=f.tile_edge();let (tx,ty)=(k.x*e,k.y*e);
        let (sx,ex)=(tx.max(r.x0),(tx+e).min(r.x0+r.width));
        let (sy,ey)=(ty.max(r.y0),(ty+e).min(r.y0+r.height));
        if sx>=ex||sy>=ey{return Ok(());}
        let state=f.tile_state(k).ok_or("missing virtual tile source")?;
        for y in sy..ey{for x in sx..ex{
            let value=match state{ None=>FULL_FROST,Some(FrostTileState::Clear)=>0,
                Some(FrostTileState::Mixed(b))=>*b.get(((y-ty)*e+(x-tx)) as usize).ok_or("virtual tile mixed shape")? };
            self.write(bytes,x-r.x0+1,y-r.y0+1,value,&mut mark)?;
        }}
        Ok(())
    }
}
/// Exact per-texel identity, including canonical neighboring-face gutters.
#[derive(Clone, Debug)]
struct Gutters {
    bottom: Vec<FrostCell>,
    top: Vec<FrostCell>,
    left: Vec<FrostCell>,
    right: Vec<FrostCell>,
}
impl Gutters {
    fn build(rect: SnowHeightfieldRect, frost: &FrostSurface) -> Result<Self, String> {
        let [w, h] = rect.texture_dimensions();
        let n = f64::from(frost.face_resolution());
        let cell = |x: u32, y: u32| {
            let cx = i64::from(rect.x0) + i64::from(x) - 1;
            let cy = i64::from(rect.y0) + i64::from(y) - 1;
            if cx >= 0 && cy >= 0 && (cx as f64) < n && (cy as f64) < n {
                return Ok(FrostCell {
                    face: rect.face,
                    x: cx as u32,
                    y: cy as u32,
                });
            }
            // Outside the face (not merely outside the page): project the
            // adjacent cell center through the canonical cube chart owner.
            let uv = |a: i64| -1. + 2. * (a as f64 + 0.5) / n;
            frost
                .cell_at(rect.face.direction(uv(cx), uv(cy)))
                .ok_or_else(|| "unavailable cross-face gutter".to_owned())
        };
        Ok(Self {
            bottom: (0..w).map(|x| cell(x, 0)).collect::<Result<_, _>>()?,
            top: (0..w).map(|x| cell(x, h - 1)).collect::<Result<_, _>>()?,
            left: (1..h - 1).map(|y| cell(0, y)).collect::<Result<_, _>>()?,
            right: (1..h - 1)
                .map(|y| cell(w - 1, y))
                .collect::<Result<_, _>>()?,
        })
    }
    fn cell(&self, rect: SnowHeightfieldRect, x: u32, y: u32) -> Option<FrostCell> {
        let [w, h] = rect.texture_dimensions();
        if x >= w || y >= h {
            return None;
        }
        if y == 0 {
            return self.bottom.get(x as usize).copied();
        }
        if y == h - 1 {
            return self.top.get(x as usize).copied();
        }
        if x == 0 {
            return self.left.get(y as usize - 1).copied();
        }
        if x == w - 1 {
            return self.right.get(y as usize - 1).copied();
        }
        Some(FrostCell {
            face: rect.face,
            x: rect.x0 + x - 1,
            y: rect.y0 + y - 1,
        })
    }
    fn iter(&self, rect: SnowHeightfieldRect) -> impl Iterator<Item = (u32, u32, FrostCell)> + '_ {
        let [w, h] = rect.texture_dimensions();
        self.bottom
            .iter()
            .enumerate()
            .map(|(x, &c)| (x as u32, 0, c))
            .chain(
                self.top
                    .iter()
                    .enumerate()
                    .map(move |(x, &c)| (x as u32, h - 1, c)),
            )
            .chain(
                self.left
                    .iter()
                    .enumerate()
                    .map(|(y, &c)| (0, y as u32 + 1, c)),
            )
            .chain(
                self.right
                    .iter()
                    .enumerate()
                    .map(move |(y, &c)| (w - 1, y as u32 + 1, c)),
            )
    }
}

/// Canonical dirty upload rectangle in texture texels including gutters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SnowHeightfieldUpload {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Fixed body-space Earth bounds expanded by supplied maximum snow height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnowHeightfieldBounds {
    pub min_body: DVec3,
    pub max_body: DVec3,
}
impl SnowHeightfieldBounds {
    pub fn expanded(self, max_height_m: f64) -> Option<Self> {
        if !max_height_m.is_finite() || max_height_m < 0. {
            return None;
        }
        let pad = DVec3::splat(max_height_m);
        Some(Self {
            min_body: self.min_body - pad,
            max_body: self.max_body + pad,
        })
    }
}

/// CPU-side exact canonical mask and unchanged actual source triangles for
/// an R8Unorm image. Zero is authoritative only at represented texels, not
/// inferred from filtered height, missing pages or failed construction.
#[derive(Clone, Debug)]
pub struct SnowHeightfieldPage {
    pub rect: SnowHeightfieldRect,
    pub revision: u64,
    pub mesh: SurfaceMeshData,
    pub texels: Vec<u8>,
    pub edge_owns_boundary: [bool; 4],
    /// LL, LR, UL, UR canonical exact boundary texel including gutter.
    pub corner_texels: [[u32; 2]; 4],
    /// Conservative old-shell boundary eligibility; cube outer edges fail
    /// closed here and require a paired actual page seam proof instead.
    pub pristine_boundary: [bool; 4],
    pub bounds: SnowHeightfieldBounds,
    pub spec: ChunkMeshSpec,
    radius_m: f64,
    resolution: u32,
    gutters: Gutters,
    chart_color: Vec<[f32; 4]>,
    tile_signs: TileSigns,
    source_edges: [Vec<DVec3>; 4],
    gutter_index: Arc<BTreeMap<FrostTileKey, Vec<(u32,u32,FrostCell)>>>,
    support_index: Arc<OnceLock<Result<WallSupportIndex,String>>>,
    atlas: Option<FrostAtlas>,
    initial_dirty:Option<Arc<[FrostTileKey]>>,
}

fn chart_components(face: FrostFace, p: DVec3) -> (f64, f64, f64) {
    match face {
        FrostFace::PosX => (p.x, -p.z, p.y),
        FrostFace::NegX => (-p.x, p.z, p.y),
        FrostFace::PosY => (p.y, p.x, -p.z),
        FrostFace::NegY => (-p.y, p.x, p.z),
        FrostFace::PosZ => (p.z, p.x, p.y),
        FrostFace::NegZ => (-p.z, -p.x, p.y),
    }
}
fn chart_uv(rect: SnowHeightfieldRect, n: u32, p: DVec3) -> Option<([f64; 2], f64)> {
    let (a, u, v) = chart_components(rect.face, p);
    if !(a > 0.) || !p.is_finite() {
        return None;
    }
    let n = 0.5 * f64::from(n);
    Some((
        [
            (n * (u / a + 1.) - f64::from(rect.x0)) / f64::from(rect.width),
            (n * (v / a + 1.) - f64::from(rect.y0)) / f64::from(rect.height),
        ],
        a,
    ))
}
fn edge_slot(edge: ChunkEdge) -> usize {
    match edge {
        ChunkEdge::UMin => 0,
        ChunkEdge::UMax => 1,
        ChunkEdge::VMin => 2,
        ChunkEdge::VMax => 3,
    }
}
fn axis_rank(face: FrostFace) -> u8 {
    match face {
        FrostFace::PosX | FrostFace::NegX => 0,
        FrostFace::PosY | FrostFace::NegY => 1,
        _ => 2,
    }
}

/// Shared one-cell exact texture projection. Uniform actual tiles copy row
/// spans; mixed tiles copy their real canonical bytes. No per-cell sphere
/// normalization for interiors, even on a multi-million-texel chunk.
fn copy_tile(
    rect: SnowHeightfieldRect,
    frost: &FrostSurface,
    key: FrostTileKey,
    texels: &mut [u8],
) -> Result<Option<SnowHeightfieldUpload>, String> {
    if key.face != rect.face {
        return Ok(None);
    }
    let edge = frost.tile_edge();
    let (tx, ty) = (key.x * edge, key.y * edge);
    let (x0, x1, y0, y1) = (
        tx.max(rect.x0),
        (tx + edge).min(rect.x0 + rect.width),
        ty.max(rect.y0),
        (ty + edge).min(rect.y0 + rect.height),
    );
    if x0 >= x1 || y0 >= y1 {
        return Ok(None);
    }
    let state = frost.tile_state(key).ok_or("unavailable exact tile")?;
    if let Some(FrostTileState::Mixed(bytes)) = state {
        if bytes.len() != (edge * edge) as usize {
            return Err("invalid mixed row".into());
        }
    }
    let stride = rect.width + 2;
    for y in y0..y1 {
        let start = ((y - rect.y0 + 1) * stride + x0 - rect.x0 + 1) as usize;
        let row = &mut texels[start..start + (x1 - x0) as usize];
        match state {
            None => row.fill(FULL_FROST),
            Some(FrostTileState::Clear) => row.fill(0),
            Some(FrostTileState::Mixed(bytes)) => {
                let i = ((y - ty) * edge + x0 - tx) as usize;
                let len = row.len();
                row.copy_from_slice(&bytes[i..i + len]);
            }
        }
    }
    Ok(Some(SnowHeightfieldUpload {
        x: x0 - rect.x0 + 1,
        y: y0 - rect.y0 + 1,
        width: x1 - x0,
        height: y1 - y0,
    }))
}
fn texture_with_gutters(
    rect: SnowHeightfieldRect,
    frost: &FrostSurface,
) -> Result<(Vec<u8>, Gutters), String> {
    rect.validate(frost.face_resolution())?;
    let mut texels = vec![FULL_FROST; rect.byte_len()?];
    let edge = frost.tile_edge();
    for ty in rect.y0 / edge..=(rect.y0 + rect.height - 1) / edge {
        for tx in rect.x0 / edge..=(rect.x0 + rect.width - 1) / edge {
            copy_tile(
                rect,
                frost,
                FrostTileKey {
                    face: rect.face,
                    x: tx,
                    y: ty,
                },
                &mut texels,
            )?;
        }
    }
    let gutters = Gutters::build(rect, frost)?;
    for (x, y, c) in gutters.iter(rect) {
        texels[(y * (rect.width + 2) + x) as usize] =
            frost.frost_cell(c).ok_or("unavailable exact gutter")?;
    }
    Ok((texels, gutters))
}
/// Isolated authoritative texture page, composable into a later resident
/// page table, never an assertion of mesh coverage outside this rectangle.
pub fn build_snow_heightfield_texture(
    rect: SnowHeightfieldRect,
    frost: &FrostSurface,
) -> Result<Vec<u8>, String> {
    texture_with_gutters(rect, frost).map(|(bytes, _)| bytes)
}

fn edge_and_corner_owners(
    rect: SnowHeightfieldRect,
    frost: &FrostSurface,
    gutters: &Gutters,
) -> Result<([bool; 4], [[u32; 2]; 4]), String> {
    let n = frost.face_resolution();
    let [w, h] = rect.texture_dimensions();
    let own = axis_rank(rect.face);
    let edge = |x: u32, y: u32| {
        gutters
            .cell(rect, x, y)
            .map(|c| own < axis_rank(c.face))
            .unwrap_or(false)
    };
    let owners = [
        rect.x0 > 0 || edge(0, h / 2),
        rect.x0 + rect.width == n && edge(w - 1, h / 2),
        rect.y0 > 0 || edge(w / 2, 0),
        rect.y0 + rect.height == n && edge(w / 2, h - 1),
    ];
    let mut corners = [[0; 2]; 4];
    for i in 0..4 {
        let upper_x = i % 2 == 1;
        let upper_y = i / 2 == 1;
        let x = rect.x0 + if upper_x { rect.width } else { 0 };
        let y = rect.y0 + if upper_y { rect.height } else { 0 };
        let uv = |a: u32| -1. + 2. * f64::from(a) / f64::from(n);
        let actual = frost
            .cell_at(rect.face.direction(uv(x), uv(y)))
            .ok_or("invalid corner owner")?;
        let (xs, ys) = (
            if upper_x { [w - 2, w - 1] } else { [0, 1] },
            if upper_y { [h - 2, h - 1] } else { [0, 1] },
        );
        let mut found = None;
        for ty in ys {
            for tx in xs {
                if gutters.cell(rect, tx, ty) == Some(actual) {
                    found = Some([tx, ty]);
                }
            }
        }
        corners[i] = found.ok_or("unrepresented canonical corner")?;
    }
    Ok((owners, corners))
}

/// Read-only current-cut admission for a single heightfield pilot retaining
/// the existing CPU neighbors. The caller must bind `rect` to its actual
/// current Earth request (via `SnowHeightfieldRect::for_chunk`) and world /
/// source identity; this proves only the canonical padded boundary, not
/// texture/material readiness or permission to clear pending work.
///
/// Every intersecting canonical tile in the conservative shoulder band,
/// including the one-cell gutter, must be genuinely pristine (omitted).
/// Mixed or clear tiles fail closed, even if an individual edge sample is
/// still full. A cube-face boundary fails closed until an actual reciprocal
/// multi-page ownership proof exists. Work is proportional to the boundary
/// band in tiles, not the page interior; no texture allocation, sampling,
/// mutation, or receipt bookkeeping is performed here.
pub fn certify_live_pilot_boundary(
    rect: SnowHeightfieldRect,
    frost: &FrostSurface,
) -> Result<(), String> {
    certify_pristine_outer_edges(rect,frost,[true;4])
}
/// Verify only the unpaired edges of an atomic group. Indices are in the
/// frost chart, not ChunkGrid order: XMin, XMax, YMin, YMax.
pub fn certify_pristine_outer_edges(rect:SnowHeightfieldRect,frost:&FrostSurface,required:[bool;4])->Result<(),String>{
    let n=frost.face_resolution();
    if rect.width==0||rect.height==0||rect.x0.checked_add(rect.width).is_none_or(|x|x>n)||rect.y0.checked_add(rect.height).is_none_or(|y|y>n){
        return Err("invalid pilot boundary".into());
    }
    if let Some(edge) = pristine_selected_boundary(rect, frost, required)
        .iter()
        .position(|&pristine| !pristine)
    {
        return Err(format!(
            "canonical padded pilot boundary not pristine: {edge}"
        ));
    }
    Ok(())
}

/// Old CPU shell may be retained on a neighboring chunk only if a real
/// padded canonical band has no thawed bytes at all. Whole mixed tiles are
/// conservatively rejected even if their changed bytes lie outside the band.
pub fn guard_cells(frost:&FrostSurface)->u32 {
    ((4.*0.063*f64::from(frost.face_resolution())/(2.*frost.radius_m())).ceil() as u32).saturating_add(3)
}
/// Conservative chart-local typed receipt filter. Dimension arithmetic is
/// widened before extending the support/kernel band. A cross-face page never
/// uses this shortcut; it lacks a whole pristine CPU seam certificate.
pub fn changed_guard_edges(r:SnowHeightfieldRect,k:FrostTileKey,e:u32,p:u32)->[bool;4]{
    if k.face!=r.face||e==0{return [false;4];}
    let (a,b,c,d,p)=(u64::from(r.x0),u64::from(r.x0)+u64::from(r.width),u64::from(r.y0),u64::from(r.y0)+u64::from(r.height),u64::from(p));
    let (x,y,e)=(u64::from(k.x)*u64::from(e),u64::from(k.y)*u64::from(e),u64::from(e));
    let hit=|x0:u64,x1:u64,y0:u64,y1:u64| x<x1 && x+e>x0 && y<y1 && y+e>y0;
    [hit(a.saturating_sub(p),a+p,c.saturating_sub(p),d+p),hit(b.saturating_sub(p),b+p,c.saturating_sub(p),d+p),
     hit(a.saturating_sub(p),b+p,c.saturating_sub(p),c+p),hit(a.saturating_sub(p),b+p,d.saturating_sub(p),d+p)]
}
fn pristine_boundary(rect:SnowHeightfieldRect,frost:&FrostSurface)->[bool;4]{pristine_selected_boundary(rect,frost,[true;4])}
fn pristine_selected_boundary(rect:SnowHeightfieldRect,frost:&FrostSurface,required:[bool;4])->[bool;4]{
    let n = frost.face_resolution();
    let e = frost.tile_edge();
    // Existing 6.3cm shoulder kernel: conservative cube-chart reach plus
    // rounding and fractional source-chunk bounds, no visual inference.
    let pad=guard_cells(frost);
    let check = |x0: Option<u32>, x1: Option<u32>, y0: Option<u32>, y1: Option<u32>| {
        let (Some(x0), Some(x1), Some(y0), Some(y1)) = (x0, x1, y0, y1) else {
            return false;
        };
        if x0 >= x1 || y0 >= y1 || x1 > n || y1 > n {
            return false;
        }
        (y0 / e..=(y1 - 1) / e).all(|y| {
            (x0 / e..=(x1 - 1) / e).all(|x| {
                matches!(
                    frost.tile_state(FrostTileKey {
                        face: rect.face,
                        x,
                        y
                    }),
                    Some(None)
                )
            })
        })
    };
    let (x0, x1, y0, y1) = (
        rect.x0,
        rect.x0 + rect.width,
        rect.y0,
        rect.y0 + rect.height,
    );
    [
        !required[0] || check(
            x0.checked_sub(pad),
            x0.checked_add(pad),
            y0.checked_sub(pad),
            y1.checked_add(pad),
        ),
        !required[1] || check(
            x1.checked_sub(pad),
            x1.checked_add(pad),
            y0.checked_sub(pad),
            y1.checked_add(pad),
        ),
        !required[2] || check(
            x0.checked_sub(pad),
            x1.checked_add(pad),
            y0.checked_sub(pad),
            y0.checked_add(pad),
        ),
        !required[3] || check(
            x0.checked_sub(pad),
            x1.checked_add(pad),
            y1.checked_sub(pad),
            y1.checked_add(pad),
        ),
    ]
}

impl SnowHeightfieldPage {
    pub fn build_full_chunk(
        geometry: &ChunkGeometry,
        frost: &FrostSurface,
        revision: u64,
    ) -> Result<Self, String> {
        let rect = SnowHeightfieldRect::for_chunk(geometry.spec, frost.face_resolution())?;
        Self::build(geometry, frost, rect, revision)
    }
    /// Same complete, uncut original chunk support, with bounded physical subpages.
    pub fn build_virtual_chunk(geometry:&ChunkGeometry, frost:&FrostSurface, revision:u64)->Result<Self,String>{
        let rect=SnowHeightfieldRect::canonical_chunk(geometry.spec,frost.face_resolution())?;
        Self::build_mode(geometry,frost,rect,revision,true)
    }
    /// This native pilot requires the whole actual source chunk. A caller
    /// requesting a subpage may use build_snow_heightfield_texture, but may
    /// not suppress the old shell outside a proven represented mesh.
    pub fn build(
        geometry: &ChunkGeometry,
        frost: &FrostSurface,
        rect: SnowHeightfieldRect,
        revision: u64,
    ) -> Result<Self, String> {
        Self::build_mode(geometry,frost,rect,revision,false)
    }
    fn build_mode(geometry:&ChunkGeometry,frost:&FrostSurface,rect:SnowHeightfieldRect,revision:u64,paged:bool)->Result<Self,String>{
        let n = frost.face_resolution();
        let radius = frost.radius_m();
        if rect != SnowHeightfieldRect::canonical_chunk(geometry.spec, n)? {
            return Err("partial page cannot replace entire source shell".into());
        }
        let mut mesh = geometry.earth.clone();
        if mesh.vertices.is_empty()
            || mesh.indices.is_empty()
            || mesh.indices.len() % 3 != 0
            || mesh
                .indices
                .iter()
                .any(|&i| i as usize >= mesh.vertices.len())
        {
            return Err("invalid actual source topology".into());
        }
        let mut chart_color = Vec::with_capacity(mesh.vertices.len());
        let mut min = DVec3::splat(f64::INFINITY);
        let mut max = DVec3::splat(f64::NEG_INFINITY);
        for v in &mut mesh.vertices {
            if !v.body_normal.is_finite() || !v.body_position.is_finite() {
                return Err("invalid actual Earth vertex".into());
            }
            let (uv, major) =
                chart_uv(rect, n, v.body_position).ok_or("invalid actual Earth chart")?;
            if uv.iter().any(|&u| u < -1e-8 || u > 1. + 1e-8) {
                return Err("source outside represented page".into());
            }
            let uv = uv.map(|u| u.clamp(0., 1.));
            let w = major / radius;
            // Projective interpolation preserves the actual face chart of
            // planar Earth triangles. Fragment code divides color.xy/color.z;
            // UV0 remains direct at the original static support vertices.
            v.uv0 = uv.map(|u| u as f32);
            chart_color.push([(uv[0] * w) as f32, (uv[1] * w) as f32, w as f32, 1.]);
            min = min.min(v.body_position);
            max = max.max(v.body_position);
        }
        let mut initial_keys=BTreeSet::new();
        let (texels, gutters, atlas) = if paged {
            let (mut atlas,mut bytes)=FrostAtlas::empty(rect)?;
            let gutters=Gutters::build(rect,frost)?;
            let e=frost.tile_edge();
            visit_live_atlas_tiles(rect,frost,|k|{
                initial_keys.insert(k);
                atlas.copy_tile(&mut bytes,rect,frost,k,|_|{})
            })?;
            for (x,y,c) in gutters.iter(rect){
                let v=frost.frost_cell(c).ok_or("missing exact gutter")?;
                if v!=FULL_FROST{initial_keys.insert(FrostTileKey{face:c.face,x:c.x/e,y:c.y/e});}
                atlas.write(&mut bytes,x,y,v,|_|{})?;
            }
            (bytes,gutters,Some(atlas))
        }else{let (t,g)=texture_with_gutters(rect,frost)?;(t,g,None)};
        let mut gutter_index:BTreeMap<FrostTileKey,Vec<(u32,u32,FrostCell)>>=BTreeMap::new();
        let tile_edge=frost.tile_edge();
        for (x,y,c) in gutters.iter(rect){
            gutter_index.entry(FrostTileKey{face:c.face,x:c.x/tile_edge,y:c.y/tile_edge}).or_default().push((x,y,c));
        }
        let tile_signs = if paged{TileSigns::build_indexed(rect,frost,&initial_keys)?}else{TileSigns::build(rect, frost)?};
        let (edge_owns_boundary, corner_texels) = edge_and_corner_owners(rect, frost, &gutters)?;
        let source_edges = std::array::from_fn(|i| {
            geometry
                .edge(ChunkEdge::ALL[i])
                .iter()
                .filter_map(|&v| {
                    geometry
                        .earth
                        .vertices
                        .get(v as usize)
                        .map(|v| v.body_position)
                })
                .collect::<Vec<_>>()
        });
        if source_edges.iter().any(|e| e.len() < 2) {
            return Err("missing actual source edge".into());
        }
        Ok(Self {
            rect,
            revision,
            mesh,
            texels,
            edge_owns_boundary,
            corner_texels,
            pristine_boundary: pristine_boundary(rect, frost),
            bounds: SnowHeightfieldBounds {
                min_body: min,
                max_body: max,
            },
            spec: geometry.spec,
            radius_m: radius,
            resolution: n,
            gutters,
            chart_color,
            tile_signs,
            source_edges, gutter_index:Arc::new(gutter_index),
            support_index:Arc::new(OnceLock::new()), atlas, initial_dirty:paged.then(||initial_keys.into_iter().collect::<Vec<_>>().into()),
        })
    }
    pub fn texture_dimensions(&self) -> [u32; 2] {
        self.rect.texture_dimensions()
    }
    pub fn is_virtual(&self)->bool { self.atlas.is_some() }
    pub fn storage_dimensions(&self)->[u32;2] {
        self.atlas.as_ref().map_or_else(||self.texture_dimensions(),|_|[FROST_ATLAS_SIDE;2])
    }
    pub fn pristine_outer_ring(&self)->bool {
        let [w,h]=self.texture_dimensions();
        w>=4 && h>=4 && (0..w).all(|x| [0,1,h-2,h-1].into_iter().all(|y|self.exact_texel(x,y)==Some(FULL_FROST)))
        && (0..h).all(|y| [0,1,w-2,w-1].into_iter().all(|x|self.exact_texel(x,y)==Some(FULL_FROST)))
    }
    pub fn cell_at_texel(&self, x: u32, y: u32) -> Option<FrostCell> {
        self.gutters.cell(self.rect, x, y)
    }
    pub fn exact_texel(&self, x: u32, y: u32) -> Option<u8> {
        self.cell_at_texel(x, y)?;
        if let Some(atlas)=&self.atlas{return atlas.read(&self.texels,x,y);}
        self.texels
            .get((y * (self.rect.width + 2) + x) as usize)
            .copied()
    }
    pub fn to_bevy_mesh(&self, frame: LocalFrame) -> Result<Mesh, String> {
        // Prepass/shadow pipelines may omit NORMAL; carry the exact same
        // actual Earth support normal in a signed octahedral UV1 attribute.
        let normals = self
            .mesh
            .vertices
            .iter()
            .map(|v| {
                let n = frame.vector_to_local(v.body_normal);
                let denom = n.abs().element_sum();
                if !n.is_finite() || denom <= 0. {
                    return Err("invalid source normal".to_owned());
                }
                let n = n / denom;
                let sign = |v: f64| if v < 0. { -1. } else { 1. };
                let uv = if n.z < 0. {
                    [(1. - n.y.abs()) * sign(n.x), (1. - n.x.abs()) * sign(n.y)]
                } else {
                    [n.x, n.y]
                };
                Ok(uv.map(|v| v as f32))
            })
            .collect::<Result<Vec<_>, String>>()?;
        Ok(self
            .mesh
            .to_bevy_mesh(frame)
            .map_err(str::to_owned)?
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.chart_color.clone())
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, normals))
    }
    /// CPU mirror of the actual fixed top shader's UV0 height sampling.
    /// Only height is bilinear; canonical fragment zero remains exact and
    /// unaffected. Border vertices use the same integer owner/corner texel.
    fn simple_vertex_fraction(&self, uv: [f32; 2]) -> Option<f32> {
        if uv.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let core = [self.rect.width as i32, self.rect.height as i32];
        let lo = [uv[0] <= 0., uv[1] <= 0.];
        let hi = [uv[0] >= 1., uv[1] >= 1.];
        if (lo[0] || hi[0]) && (lo[1] || hi[1]) {
            let p = self.corner_texels[usize::from(hi[0]) + 2 * usize::from(hi[1])];
            return self.exact_texel(p[0], p[1]).map(|b| f32::from(b) / 255.);
        }
        if lo[0] || lo[1] || hi[0] || hi[1] {
            let mut p = std::array::from_fn::<_, 2, _>(|i| {
                (uv[i].clamp(0., 1.) * core[i] as f32).floor() as i32 + 1
            });
            for i in 0..2 {
                if lo[i] {
                    p[i] = i32::from(self.edge_owns_boundary[i * 2]);
                }
                if hi[i] {
                    p[i] = core[i] + i32::from(!self.edge_owns_boundary[i * 2 + 1]);
                }
                p[i] = p[i].clamp(0, core[i] + 1);
            }
            return self
                .exact_texel(p[0] as u32, p[1] as u32)
                .map(|b| f32::from(b) / 255.);
        }
        let grid = std::array::from_fn::<_, 2, _>(|i| uv[i] * core[i] as f32 + 0.5);
        let a = grid.map(|v| v.floor() as i32);
        let t = std::array::from_fn::<_, 2, _>(|i| grid[i] - a[i] as f32);
        let sample = |dx: i32, dy: i32| {
            self.exact_texel(
                (a[0] + dx).clamp(0, core[0] + 1) as u32,
                (a[1] + dy).clamp(0, core[1] + 1) as u32,
            )
            .map(f32::from)
        };
        let mix = |a: f32, b: f32, t: f32| a * (1. - t) + b * t;
        Some(
            mix(
                mix(sample(0, 0)?, sample(1, 0)?, t[0]),
                mix(sample(0, 1)?, sample(1, 1)?, t[0]),
                t[1],
            ) / 255.,
        )
    }
    /// Precompute only the fixed source top vertices, in the same local f32
    /// frame, UV0 and signed oct normal representation as the uploaded mesh.
    /// A simple wall's endpoints must interpolate THESE vertices rather
    /// than re-sampling height/normal independently at the contour. Float
    /// arithmetic follows the shader expression; backend FMA/normalization
    /// rounding may differ by a few ULP, not by a whole snow cell/height.
    pub fn simple_displaced_vertices(
        &self,
        frame: LocalFrame,
        nominal: f32,
    ) -> Result<Vec<Vec3>, String> {
        if !nominal.is_finite() || nominal < 0. {
            return Err("invalid simple top nominal depth".into());
        }
        self.mesh
            .vertices
            .iter()
            .map(|v| {
                let p = frame.body_to_local(v.body_position).as_vec3();
                let n = frame.vector_to_local(v.body_normal);
                let denom = n.abs().element_sum();
                if !n.is_finite() || denom <= 0. || !p.is_finite() {
                    return Err("invalid simple top support".into());
                }
                // Exactly the UV1 encoder from to_bevy_mesh; then the shader's
                // f32 decoder, not a second high-precision normal sample.
                let n = n / denom;
                let sign64 = |v: f64| if v < 0. { -1. } else { 1. };
                let oct = if n.z < 0. {
                    [
                        (1. - n.y.abs()) * sign64(n.x),
                        (1. - n.x.abs()) * sign64(n.y),
                    ]
                } else {
                    [n.x, n.y]
                }
                .map(|v| v as f32);
                let mut normal = Vec3::new(oct[0], oct[1], 1. - oct[0].abs() - oct[1].abs());
                if normal.z < 0. {
                    let sign = |v: f32| if v < 0. { -1. } else { 1. };
                    normal = Vec3::new(
                        (1. - normal.y.abs()) * sign(normal.x),
                        (1. - normal.x.abs()) * sign(normal.y),
                        normal.z,
                    );
                }
                let normal = normal
                    .try_normalize()
                    .ok_or("invalid decoded simple top normal")?;
                let fraction = self
                    .simple_vertex_fraction(v.uv0)
                    .ok_or("unrepresented simple top height sample")?;
                let depth = 0.003_f32.max(nominal * fraction);
                let result = p + normal * depth;
                if !result.is_finite() {
                    return Err("invalid displaced simple top vertex".into());
                }
                Ok(result)
            })
            .collect()
    }
    pub fn pair_fits(a: SnowHeightfieldRect, b: SnowHeightfieldRect) -> bool {
        a.byte_len()
            .ok()
            .zip(b.byte_len().ok())
            .and_then(|(a, b)| a.checked_add(b))
            .is_some_and(|sum| sum <= SNOW_HEIGHTFIELD_PAIR_MAX_BYTES)
    }
    /// Exact products of canonical confirmed dirty tile keys for this
    /// revision; caller must supply the complete authoritative change set.
    /// Rebuild from current cut if it cannot prove that completeness.
    /// Return bounded upload blocks, not full-page reallocation/repacking.
    /// A caller must discard this candidate on any error; revision is advanced
    /// only after all confirmed rows and gutters have been installed.
    pub fn refresh_dirty_tiles(
        &mut self,
        frost: &FrostSurface,
        dirty: &[FrostTileKey],
        revision: u64,
    ) -> Result<Vec<SnowHeightfieldUpload>, String> {
        if frost.face_resolution() != self.resolution
            || frost.radius_m().to_bits() != self.radius_m.to_bits()
            || revision <= self.revision
        {
            return Err("stale or foreign heightfield revision".into());
        }
        let edge = frost.tile_edge();
        let side = self.resolution / edge;
        if dirty.len() > 400_000 || dirty.iter().any(|k| k.x >= side || k.y >= side) {
            return Err("invalid dirty canonical tile".into());
        }
        let keys = dirty.iter().copied().collect::<BTreeSet<_>>();
        // Sorted physical 64x64 bins; tiny edits upload their exact bounding
        // boxes, not an entire 256x256 block. Header edits are coalesced too.
        let mut blocks:BTreeMap<(u32,u32),SnowHeightfieldUpload>=BTreeMap::new();
        let mut mark=|r:SnowHeightfieldUpload|{
            let side=64;
            for by in r.y/side..=(r.y+r.height-1)/side {for bx in r.x/side..=(r.x+r.width-1)/side {
                let x=r.x.max(bx*side);let y=r.y.max(by*side);
                let ex=(r.x+r.width).min((bx+1)*side);let ey=(r.y+r.height).min((by+1)*side);
                blocks.entry((by,bx)).and_modify(|v|{
                    let endx=(v.x+v.width).max(ex);let endy=(v.y+v.height).max(ey);
                    v.x=v.x.min(x);v.y=v.y.min(y);v.width=endx-v.x;v.height=endy-v.y;
                }).or_insert(SnowHeightfieldUpload{x,y,width:ex-x,height:ey-y});
            }}
        };
        for &key in &keys {
            self.tile_signs.refresh(self.rect,frost,key)?;
            if let Some(a)=self.atlas.as_mut(){
                a.copy_tile(&mut self.texels,self.rect,frost,key,&mut mark)?;
            }else if let Some(r)=copy_tile(self.rect,frost,key,&mut self.texels)?{mark(r);}
            if let Some(entries)=self.gutter_index.get(&key){
                for &(x,y,c) in entries{
                    let value=frost.frost_cell(c).ok_or("unavailable dirty gutter")?;
                    if let Some(a)=self.atlas.as_mut(){a.write(&mut self.texels,x,y,value,&mut mark)?;}
                    else {
                        let at=(y*(self.rect.width+2)+x) as usize;
                        if self.texels[at]!=value{ self.texels[at]=value;mark(SnowHeightfieldUpload{x,y,width:1,height:1}); }
                    }
                }
            }
        }
        self.initial_dirty=None;
        self.revision=revision;
        let mut touched=[false;4];let pad=guard_cells(frost);
        for k in keys{for (dst,changed) in touched.iter_mut().zip(changed_guard_edges(self.rect,k,edge,pad)){*dst|=changed;}}
        let result=pristine_selected_boundary(self.rect,frost,touched);
        for i in 0..4{if touched[i]{self.pristine_boundary[i]=result[i];}}
        Ok(blocks.into_values().collect())
    }
    fn required_edge_texels(&self, edge: ChunkEdge) -> Option<BTreeMap<FrostCell, u8>> {
        let points = &self.source_edges[edge_slot(edge)];
        let first = chart_uv(self.rect, self.resolution, *points.first()?)?.0;
        let last = chart_uv(self.rect, self.resolution, *points.last()?)?.0;
        let axis = if (first[0] - last[0]).abs() < (first[1] - last[1]).abs() {
            0
        } else {
            1
        };
        let dimensions = [self.rect.width, self.rect.height];
        let size = dimensions[axis];
        let tangent = dimensions[1 - axis];
        // Exact page relative coordinate of source edges, including edges
        // falling inside a canonical cell. Shader samples the adjacent
        // centres at floor(uv*core+0.5) and +1.
        let fixed = (first[axis] + last[axis]) * 0.5;
        let fixed_index = (fixed * f64::from(size) + 0.5)
            .floor()
            .clamp(0., f64::from(size)) as u32;
        let lo = (first[1 - axis].min(last[1 - axis]) * f64::from(tangent) + 0.5)
            .floor()
            .clamp(0., f64::from(tangent)) as u32;
        let hi = (first[1 - axis].max(last[1 - axis]) * f64::from(tangent) + 0.5)
            .floor()
            .clamp(0., f64::from(tangent)) as u32
            + 1;
        let mut out = BTreeMap::new();
        for t in lo..=hi {
            for f in fixed_index..=fixed_index + 1 {
                let (x, y) = if axis == 0 { (f, t) } else { (t, f) };
                let c = self.cell_at_texel(x, y)?;
                let v = self.exact_texel(x, y)?;
                if out.insert(c, v).is_some_and(|old| old != v) {
                    return None;
                }
            }
        }
        Some(out)
    }
    /// Actual reciprocal source support and shared canonical strip agreement.
    /// Both pages must represent the same confirmed revision. This proves
    /// only the pair interface, not surrounding old-shell eligibility.
    pub fn seam_matches(&self, other: &Self, edge: ChunkEdge, other_edge: ChunkEdge) -> bool {
        if self.revision != other.revision
            || self.resolution != other.resolution
            || self.radius_m.to_bits() != other.radius_m.to_bits()
            || self.spec.grid_side != other.spec.grid_side
        {
            return false;
        }
        let Ok(grid) = ChunkGrid::new(self.spec.grid_side) else {
            return false;
        };
        if grid.neighbor(self.spec.id, edge) != Some(other.spec.id)
            || grid.reciprocal_edge(self.spec.id, other.spec.id) != Some(other_edge)
        {
            return false;
        }
        let a = &self.source_edges[edge_slot(edge)];
        let b = &other.source_edges[edge_slot(other_edge)];
        if a.len() != b.len() || !(a.iter().eq(b.iter()) || a.iter().eq(b.iter().rev())) {
            return false;
        }
        let (Some(a), Some(b)) = (
            self.required_edge_texels(edge),
            other.required_edge_texels(other_edge),
        ) else {
            return false;
        };
        // Every bilinear support identity along the actual common Earth
        // edge must agree across both pages. If the cube corner remapping
        // cannot prove identical support, reject this pilot pair.
        !a.is_empty() && a == b
    }
}

/// Compact record for one canonical positive/zero cell edge clipped to one
/// actual immutable Earth triangle. A->B is oriented with positive on the
/// left of the outward chart. Physical barycentric weights interpolate the
/// same three displaced top vertices as the original fixed surface shader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnowContourWallRecord {
    pub owner_tile: FrostTileKey,
    pub source_triangle: u32,
    pub support: [u32; 3],
    pub bary_a: [f32; 3],
    pub bary_b: [f32; 3],
    pub positive: FrostCell,
    pub zero: FrostCell,
    pub positive_texel: [u32; 2],
    pub zero_texel: [u32; 2],
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnowContourWallExtraction {
    /// Replace these page-local tile records atomically, including empty
    /// tiles. Unlisted tile records remain exactly as previously published.
    pub rebuilt_tiles: Vec<FrostTileKey>,
    pub records: Vec<SnowContourWallRecord>,
    pub candidate_edges: usize,
}
pub const MAX_SNOW_CONTOUR_WALL_RECORDS: usize = 65_536;
const MAX_SNOW_CONTOUR_EDGES: usize = 65_536;
const CONTOUR_EPS: f64 = 1e-8;

#[derive(Debug)]
struct WallSupportTriangle {
    ids: [u32; 3],
    chart: [DVec2; 3],
    major: [f64; 3],
}
impl WallSupportTriangle {
    fn chart_weights(&self, p: DVec2) -> Option<[f64; 3]> {
        let d = self.chart[1] - self.chart[0];
        let e = self.chart[2] - self.chart[0];
        let q = p - self.chart[0];
        let den = d.perp_dot(e);
        if !den.is_finite() || den.abs() < 1e-14 {
            return None;
        }
        let v = q.perp_dot(e) / den;
        let w = d.perp_dot(q) / den;
        Some([1. - v - w, v, w])
    }
    fn clip(&self, a: DVec2, b: DVec2) -> Option<(f64, f64)> {
        let mut a = self.chart_weights(a)?;
        let mut b = self.chart_weights(b)?;
        // On-source boundary zeros use exactly the same support chord. A
        // guard much smaller than a canonical cell prevents duplicate
        // floating slivers when a segment lies on a shared triangle edge.
        for q in a.iter_mut().chain(b.iter_mut()) {
            if q.abs() < 1e-10 {
                *q = 0.;
            }
        }
        let (mut lo, mut hi) = (0.0_f64, 1.0_f64);
        for i in 0..3 {
            if a[i] < 0. && b[i] < 0. {
                return None;
            }
            if a[i] < 0. {
                lo = lo.max(a[i] / (a[i] - b[i]));
            }
            if b[i] < 0. {
                hi = hi.min(a[i] / (a[i] - b[i]));
            }
        }
        (hi - lo > CONTOUR_EPS).then_some((lo, hi))
    }
    fn physical_weights(&self, p: DVec2) -> Option<[f32; 3]> {
        let q = self.chart_weights(p)?;
        if q.iter().any(|&v| !v.is_finite() || v < -1e-7) {
            return None;
        }
        // Central projection is rational, not affine in physical space.
        // Dividing the chart barycentric weights by actual source majors
        // recovers the physical triangle interpolation exactly.
        let mut w = std::array::from_fn::<_, 3, _>(|i| q[i].max(0.) / self.major[i]);
        let sum = w.iter().sum::<f64>();
        if sum <= 0. || !sum.is_finite() {
            return None;
        }
        for w in &mut w {
            *w /= sum;
        }
        Some(w.map(|v| v as f32))
    }
}
#[derive(Debug)]
struct WallSupportIndex {
    tris: Vec<WallSupportTriangle>,
    bins: Vec<Vec<usize>>,
    side: u32,
    min: DVec2,
    max: DVec2,
}
impl WallSupportIndex {
    fn new(page: &SnowHeightfieldPage) -> Result<Self, String> {
        let side = u32::from(page.spec.segments);
        if side == 0 || side > 128 {
            return Err("invalid contour source subdivision".into());
        }
        let mut pts = Vec::with_capacity(page.mesh.vertices.len());
        let (mut min, mut max) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
        for v in &page.mesh.vertices {
            let (uv, major) = chart_uv(page.rect, page.resolution, v.body_position)
                .ok_or("invalid contour Earth projection")?;
            let p = DVec2::new(
                uv[0] * f64::from(page.rect.width),
                uv[1] * f64::from(page.rect.height),
            );
            min = min.min(p);
            max = max.max(p);
            pts.push((p, major));
        }
        if (max - min).min_element() <= 0. {
            return Err("empty contour support bounds".into());
        }
        let mut index = Self {
            tris: Vec::with_capacity(page.mesh.indices.len() / 3),
            bins: vec![Vec::new(); (side * side) as usize],
            side,
            min,
            max,
        };
        for tri in page.mesh.indices.chunks_exact(3) {
            let ids = [tri[0], tri[1], tri[2]];
            let [a, b, c] = ids.map(|i| pts[i as usize]);
            let t = WallSupportTriangle {
                ids,
                chart: [a.0, b.0, c.0],
                major: [a.1, b.1, c.1],
            };
            if t.chart_weights(a.0).is_none() {
                return Err("degenerate contour support triangle".into());
            }
            let (lo, hi) = (
                index.bin(a.0.min(b.0).min(c.0) - DVec2::splat(CONTOUR_EPS)),
                index.bin(a.0.max(b.0).max(c.0) + DVec2::splat(CONTOUR_EPS)),
            );
            let id = index.tris.len();
            index.tris.push(t);
            for y in lo[1]..=hi[1] {
                for x in lo[0]..=hi[0] {
                    index.bins[(y * side + x) as usize].push(id);
                }
            }
        }
        Ok(index)
    }
    fn bin(&self, p: DVec2) -> [u32; 2] {
        let q = (p - self.min) / (self.max - self.min) * f64::from(self.side);
        [
            q.x.floor().clamp(0., f64::from(self.side - 1)) as u32,
            q.y.floor().clamp(0., f64::from(self.side - 1)) as u32,
        ]
    }
    fn expected(&self, a: DVec2, b: DVec2) -> Option<(f64, f64)> {
        // Actual projected source rectangle, not the padded storage rect.
        let mut lo = 0.0_f64;
        let mut hi = 1.0_f64;
        for i in 0..2 {
            let d = b[i] - a[i];
            if d.abs() < CONTOUR_EPS {
                if a[i] < self.min[i] - CONTOUR_EPS || a[i] > self.max[i] + CONTOUR_EPS {
                    return None;
                }
            } else {
                let x = (self.min[i] - a[i]) / d;
                let y = (self.max[i] - a[i]) / d;
                lo = lo.max(x.min(y));
                hi = hi.min(x.max(y));
            }
        }
        (hi - lo > CONTOUR_EPS).then_some((lo, hi))
    }
    fn split(
        &self,
        page: &SnowHeightfieldPage,
        owner: FrostTileKey,
        a: DVec2,
        b: DVec2,
        positive: FrostCell,
        zero: FrostCell,
        positive_texel: [u32; 2],
        zero_texel: [u32; 2],
        cap: usize,
        out: &mut Vec<SnowContourWallRecord>,
    ) -> Result<(), String> {
        let Some((expected_lo, expected_hi)) = self.expected(a, b) else {
            return Ok(());
        };
        // Coincident physical chunk edges have a unique owner. Internal
        // same-chart edges are owned by the lower-coordinate source chunk;
        // cube edges use the canonical X/Y/Z chart tie owner.
        let axis = if (a.x - b.x).abs() < CONTOUR_EPS {
            0
        } else {
            1
        };
        let low = (a[axis] - self.min[axis]).abs() < CONTOUR_EPS;
        let high = (a[axis] - self.max[axis]).abs() < CONTOUR_EPS;
        if low || high {
            let global = a[axis]
                + f64::from(if axis == 0 {
                    page.rect.x0
                } else {
                    page.rect.y0
                });
            let at_cube = global.abs() < CONTOUR_EPS
                || (global - f64::from(page.resolution)).abs() < CONTOUR_EPS;
            if (at_cube && !page.edge_owns_boundary[axis * 2 + usize::from(high)])
                || (!at_cube && low)
            {
                return Ok(());
            }
        }
        let (lo, hi) = (
            self.bin(a.min(b) - DVec2::splat(CONTOUR_EPS)),
            self.bin(a.max(b) + DVec2::splat(CONTOUR_EPS)),
        );
        let mut candidates = Vec::new();
        for y in lo[1]..=hi[1] {
            for x in lo[0]..=hi[0] {
                candidates.extend_from_slice(&self.bins[(y * self.side + x) as usize]);
            }
        }
        candidates.sort_unstable();
        candidates.dedup();
        let mut spans = Vec::new();
        let mut cuts = vec![expected_lo, expected_hi];
        for id in candidates {
            if let Some((lo, hi)) = self.tris[id].clip(a, b) {
                let (lo, hi) = (lo.max(expected_lo), hi.min(expected_hi));
                if hi - lo > CONTOUR_EPS {
                    spans.push((id, lo, hi));
                    cuts.extend([lo, hi]);
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < CONTOUR_EPS);
        for interval in cuts.windows(2) {
            let (lo, hi) = (interval[0], interval[1]);
            if hi - lo <= CONTOUR_EPS {
                continue;
            }
            let mid = (lo + hi) * 0.5;
            // Along an immutable shared triangle edge, both surfaces are
            // identical; choose smallest original triangle ID once.
            let id = spans
                .iter()
                .filter(|(_, l, h)| mid >= *l - CONTOUR_EPS && mid <= *h + CONTOUR_EPS)
                .map(|(i, _, _)| *i)
                .min()
                .ok_or("unrepresented contour support interval")?;
            let t = &self.tris[id];
            let bary_a = t
                .physical_weights(a.lerp(b, lo))
                .ok_or("invalid contour start support")?;
            let bary_b = t
                .physical_weights(a.lerp(b, hi))
                .ok_or("invalid contour end support")?;
            if out.len() >= cap {
                return Err("contour wall record cap exceeded".into());
            }
            out.push(SnowContourWallRecord {
                owner_tile: owner,
                source_triangle: id as u32,
                support: t.ids,
                bary_a,
                bary_b,
                positive,
                zero,
                positive_texel,
                zero_texel,
            });
        }
        Ok(())
    }
}
impl SnowHeightfieldPage {
    fn contour_tiles(
        &self,
        dirty: Option<&[FrostTileKey]>,
    ) -> Result<BTreeSet<FrostTileKey>, String> {
        // A virtual page began from actual canonical state; global defaults
        // are all-positive and have no edges. Full extraction after a refresh
        // must not use this one-time initial list.
        let dirty=dirty.or(self.initial_dirty.as_deref());
        let s = &self.tile_signs;
        let mut tiles = BTreeSet::new();
        let mut add = |x: u32, y: u32| {
            if s.index(x, y).is_some() {
                tiles.insert(FrostTileKey {
                    face: self.rect.face,
                    x,
                    y,
                });
            }
        };
        if let Some(dirty) = dirty {
            if dirty.len() > 400_000
                || dirty
                    .iter()
                    .any(|k| k.x >= self.resolution / s.edge || k.y >= self.resolution / s.edge)
            {
                return Err("invalid contour dirty tiles".into());
            }
            let keys = dirty.iter().copied().collect::<BTreeSet<_>>();
            for k in &keys {
                if k.face == self.rect.face {
                    // Rebuild local owners on both sides of any changed cell
                    // adjacency, including at a clipped canonical tile edge.
                    for y in k.y.saturating_sub(1)..=k.y + 1 {
                        for x in k.x.saturating_sub(1)..=k.x + 1 {
                            add(x, y);
                        }
                    }
                }
            }
            // Cross-face gutter mutations can affect a page edge owner even
            // though the canonical changed tile belongs to another chart.
            for key in &keys {if let Some(entries)=self.gutter_index.get(key){for &(x,y,_) in entries{
                let cx=self.rect.x0+x.clamp(1,self.rect.width)-1;
                let cy=self.rect.y0+y.clamp(1,self.rect.height)-1;
                add(cx/s.edge,cy/s.edge);
            }}}
        } else {
            for y in s.ty0..s.ty0 + s.height {
                for x in s.tx0..s.tx0 + s.width {
                    add(x, y);
                }
            }
        }
        Ok(tiles)
    }
    /// Build only page-local owner tiles and one canonical adjacency halo.
    /// Uniform same-sign tile interiors are skipped completely; only actual
    /// mixed tiles and differing boundary rows inspect cell bytes. No full
    /// surface mesh construction and no change to authoritative heat state.
    pub fn extract_contour_walls(
        &self,
        dirty: Option<&[FrostTileKey]>,
        max_records: usize,
    ) -> Result<SnowContourWallExtraction, String> {
        let cap = max_records.min(MAX_SNOW_CONTOUR_WALL_RECORDS);
        let support = self.support_index.get_or_init(||WallSupportIndex::new(self)).as_ref().map_err(Clone::clone)?;
        let tiles = self.contour_tiles(dirty)?;
        let mut result = SnowContourWallExtraction {
            rebuilt_tiles: tiles.iter().copied().collect(),
            ..Default::default()
        };
        let s = &self.tile_signs;
        let mut edge =
            |owner: FrostTileKey, x: u32, y: u32, horizontal: bool| -> Result<(), String> {
                // x/y are the texture addresses of the lower-coordinate cell;
                // the neighbor (+x or +y) may be a real canonical gutter.
                let (nx, ny) = if horizontal { (x, y + 1) } else { (x + 1, y) };
                let a = self
                    .exact_texel(x, y)
                    .ok_or("unrepresented contour scalar")?;
                let b = self
                    .exact_texel(nx, ny)
                    .ok_or("unrepresented contour neighbor")?;
                if (a == 0) == (b == 0) {
                    return Ok(());
                }
                result.candidate_edges += 1;
                if result.candidate_edges > MAX_SNOW_CONTOUR_EDGES {
                    return Err("contour candidate edge cap exceeded".into());
                }
                let ca = self
                    .cell_at_texel(x, y)
                    .ok_or("unrepresented contour identity")?;
                let cb = self
                    .cell_at_texel(nx, ny)
                    .ok_or("unrepresented contour neighbor identity")?;
                if ca == cb {
                    return Err("aliased positive/zero canonical edge".into());
                }
                let positive = if a > 0 { ca } else { cb };
                let zero = if a == 0 { ca } else { cb };
                // Convert texture lower cell edges to relative canonical chart
                // coordinates, including outer gutters at x/y==0.
                let px = f64::from(x) - 1.;
                let py = f64::from(y) - 1.;
                let (mut p, mut q) = if horizontal {
                    (DVec2::new(px, py + 1.), DVec2::new(px + 1., py + 1.))
                } else {
                    (DVec2::new(px + 1., py), DVec2::new(px + 1., py + 1.))
                };
                // +chart-u has positive-v on its left; +chart-v has
                // negative-u on its left. Reverse the opposite cases.
                if (horizontal && a > 0) || (!horizontal && b > 0) {
                    std::mem::swap(&mut p, &mut q);
                }
                let (positive_texel, zero_texel) = if a > 0 {
                    ([x, y], [nx, ny])
                } else {
                    ([nx, ny], [x, y])
                };
                support.split(
                    self,
                    owner,
                    p,
                    q,
                    positive,
                    zero,
                    positive_texel,
                    zero_texel,
                    cap,
                    &mut result.records,
                )
            };
        for owner in tiles {
            let kx = owner.x * s.edge;
            let ky = owner.y * s.edge;
            let x0 = kx.max(self.rect.x0) - self.rect.x0 + 1;
            let y0 = ky.max(self.rect.y0) - self.rect.y0 + 1;
            let x1 = (kx + s.edge).min(self.rect.x0 + self.rect.width) - self.rect.x0 + 1;
            let y1 = (ky + s.edge).min(self.rect.y0 + self.rect.height) - self.rect.y0 + 1;
            let class = s
                .get(owner.x, owner.y)
                .ok_or("missing contour owner tile")?;
            if class == 2 {
                for y in y0..y1 {
                    for x in x0..x1 {
                        if x + 1 < x1 {
                            edge(owner, x, y, false)?;
                        }
                        if y + 1 < y1 {
                            edge(owner, x, y, true)?;
                        }
                    }
                }
            }
            // Canonical right/top adjacency belongs to lower coordinate
            // tile, regardless of which scalar is positive.
            if x1 == self.rect.width + 1 || class == 2 || s.get(owner.x + 1, owner.y) != Some(class)
            {
                for y in y0..y1 {
                    edge(owner, x1 - 1, y, false)?;
                }
            }
            if y1 == self.rect.height + 1
                || class == 2
                || s.get(owner.x, owner.y + 1) != Some(class)
            {
                for x in x0..x1 {
                    edge(owner, x, y1 - 1, true)?;
                }
            }
            if x0 == 1 {
                for y in y0..y1 {
                    edge(owner, 0, y, false)?;
                }
            }
            if y0 == 1 {
                for x in x0..x1 {
                    edge(owner, x, 0, true)?;
                }
            }
        }
        Ok(result)
    }
}

/// Explicit opt-in visual approximation: straight vertical wall spanning
/// a contiguous canonical zero/positive run. Both endpoints lie on real
/// immutable Earth support; internal source triangle kinks are deliberately
/// NOT split. No authority, collision, receipt or exact top coverage changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnowSimpleContourRun {
    pub owner_tile: FrostTileKey,
    pub positive_texel: [u32; 2],
    pub zero_texel: [u32; 2],
    pub length: u32,
    pub tangent_axis: u8,
    pub tangent_step: i8,
    pub body_a: DVec3,
    pub body_b: DVec3,
    pub normal_a: DVec3,
    pub normal_b: DVec3,
    /// Actual page-relative canonical endpoints, including fractional
    /// clipping at a source chunk edge. Shader must derive per-fragment
    /// tangent texel from this coordinate, not from length*t alone.
    pub uv_a: [f32; 2],
    pub uv_b: [f32; 2],
    /// Original fixed Earth triangle supports and physical interpolation
    /// weights at the two ends; source triangles may differ. The simple
    /// chord stays unsplit, but its top endpoints can now close precisely
    /// against the actual displaced fixed top, not an independent mask
    /// sample at the boundary point.
    pub support_a: [u32; 3],
    pub weights_a: [f32; 3],
    pub support_b: [u32; 3],
    pub weights_b: [f32; 3],
}
impl SnowSimpleContourRun {
    /// The caller must pass the actual same immutable page revision's fixed
    /// displaced vertex array. Re-evaluate retained runs after any new
    /// canonical revision, even if a run's local owner tile did not change.
    pub fn interpolated_tops(&self, vertices: &[Vec3]) -> Option<[Vec3; 2]> {
        let point = |ids: [u32; 3], w: [f32; 3]| {
            let a = *vertices.get(ids[0] as usize)?;
            let b = *vertices.get(ids[1] as usize)?;
            let c = *vertices.get(ids[2] as usize)?;
            let p = a * w[0] + b * w[1] + c * w[2];
            p.is_finite().then_some(p)
        };
        Some([
            point(self.support_a, self.weights_a)?,
            point(self.support_b, self.weights_b)?,
        ])
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnowSimpleContourExtraction {
    pub rebuilt_tiles: Vec<FrostTileKey>,
    pub records: Vec<SnowSimpleContourRun>,
    pub candidate_edges: usize,
}
impl WallSupportIndex {
    /// Resolve only the two endpoints of a whole run against the same
    /// immutable actual Earth index. No per-cell/per-source triangle split.
    fn simple_endpoint(
        &self,
        page: &SnowHeightfieldPage,
        p: DVec2,
    ) -> Result<(DVec3, DVec3, [f32; 2], [u32; 3], [f32; 3]), String> {
        let (lo, hi) = (
            self.bin(p - DVec2::splat(CONTOUR_EPS)),
            self.bin(p + DVec2::splat(CONTOUR_EPS)),
        );
        // Same smallest valid immutable source triangle as the old sorted
        // candidate search, without allocating/sorting a vector per endpoint.
        let mut best: Option<(usize, [f64; 3])> = None;
        for y in lo[1]..=hi[1] {
            for x in lo[0]..=hi[0] {
                for &id in &self.bins[(y * self.side + x) as usize] {
                    if best.is_some_and(|(old, _)| id >= old) {
                        continue;
                    }
                    let t = &self.tris[id];
                    let Some(q) = t.chart_weights(p) else {
                        continue;
                    };
                    if q.iter().any(|&v| !v.is_finite() || v < -1e-8) {
                        continue;
                    }
                    let mut w = std::array::from_fn::<_, 3, _>(|i| q[i].max(0.) / t.major[i]);
                    let sum = w.iter().sum::<f64>();
                    if !sum.is_finite() || sum <= 0. {
                        continue;
                    }
                    for value in &mut w {
                        *value /= sum;
                    }
                    best = Some((id, w));
                }
            }
        }
        let (id, w) = best.ok_or("unrepresented simple contour endpoint")?;
        let ids = self.tris[id].ids;
        let [a, b, c] = ids.map(|i| page.mesh.vertices[i as usize]);
        let body = a.body_position
            + (b.body_position - a.body_position) * w[1]
            + (c.body_position - a.body_position) * w[2];
        let normal = (a.body_normal * w[0] + b.body_normal * w[1] + c.body_normal * w[2])
            .try_normalize()
            .ok_or("invalid simple contour normal")?;
        let uv = [
            (p.x / f64::from(page.rect.width)).clamp(0., 1.) as f32,
            (p.y / f64::from(page.rect.height)).clamp(0., 1.) as f32,
        ];
        if !body.is_finite() {
            return Err("invalid simple contour endpoint".into());
        }
        Ok((body, normal, uv, ids, w.map(|v| v as f32)))
    }
    fn simple_run(
        &self,
        page: &SnowHeightfieldPage,
        owner: FrostTileKey,
        horizontal: bool,
        line: u32,
        first: u32,
        last: u32,
        lower_positive: bool,
        cap: usize,
        out: &mut Vec<SnowSimpleContourRun>,
    ) -> Result<(), String> {
        let (p, q) = if horizontal {
            (
                DVec2::new(f64::from(first) - 1., f64::from(line)),
                DVec2::new(f64::from(last), f64::from(line)),
            )
        } else {
            (
                DVec2::new(f64::from(line), f64::from(first) - 1.),
                DVec2::new(f64::from(line), f64::from(last)),
            )
        };
        let Some((lo, hi)) = self.expected(p, q) else {
            return Ok(());
        };
        // Same actual source boundary ownership as the exact renderer.
        let axis = usize::from(horizontal); // normal coordinate (x if vertical)
        let low = (p[axis] - self.min[axis]).abs() < CONTOUR_EPS;
        let high = (p[axis] - self.max[axis]).abs() < CONTOUR_EPS;
        if low || high {
            let global = p[axis]
                + f64::from(if axis == 0 {
                    page.rect.x0
                } else {
                    page.rect.y0
                });
            let cube = global.abs() < CONTOUR_EPS
                || (global - f64::from(page.resolution)).abs() < CONTOUR_EPS;
            if (cube && !page.edge_owns_boundary[axis * 2 + usize::from(high)]) || (!cube && low) {
                return Ok(());
            }
        }
        let (mut a, mut b) = (p.lerp(q, lo), p.lerp(q, hi));
        let tangent = 1 - axis;
        // Remove any candidate cells with no positive-length intersection
        // with the actual Earth chunk (integer / fractional page overlap).
        let first = first.max((a[tangent] + CONTOUR_EPS).floor().max(0.) as u32 + 1);
        let last = last.min((b[tangent] - CONTOUR_EPS).ceil().max(0.) as u32);
        if first > last {
            return Ok(());
        }
        let reverse = (horizontal && lower_positive) || (!horizontal && !lower_positive);
        if reverse {
            std::mem::swap(&mut a, &mut b);
        }
        let t = if reverse { last } else { first };
        let lower = if horizontal { [t, line] } else { [line, t] };
        let upper = if horizontal {
            [t, line + 1]
        } else {
            [line + 1, t]
        };
        let (positive_texel, zero_texel) = if lower_positive {
            (lower, upper)
        } else {
            (upper, lower)
        };
        let (body_a, normal_a, uv_a, support_a, weights_a) = self.simple_endpoint(page, a)?;
        let (body_b, normal_b, uv_b, support_b, weights_b) = self.simple_endpoint(page, b)?;
        if body_a.distance_squared(body_b) <= 1e-16 {
            return Err("degenerate simple contour run".into());
        }
        if out.len() >= cap {
            return Err("simple contour run cap exceeded".into());
        }
        out.push(SnowSimpleContourRun {
            owner_tile: owner,
            positive_texel,
            zero_texel,
            length: last - first + 1,
            tangent_axis: tangent as u8,
            tangent_step: if reverse { -1 } else { 1 },
            body_a,
            body_b,
            normal_a,
            normal_b,
            uv_a,
            uv_b,
            support_a,
            weights_a,
            support_b,
            weights_b,
        });
        Ok(())
    }
}
impl SnowHeightfieldPage {
    /// Simplified render-only extraction, expressly separate from the exact
    /// source-triangle contour path. Adjacent collinear zero/positive edges
    /// become one straight run, bounded at page-local owner tile boundaries
    /// so dirty replacement cannot disturb unrelated records. Overlapping
    /// melts collapse naturally because only actual current mask bytes are
    /// examined. Exact canonical sign visibility remains per fragment.
    pub fn extract_simple_edges(
        &self,
        dirty: Option<&[FrostTileKey]>,
        max_records: usize,
    ) -> Result<SnowSimpleContourExtraction, String> {
        let cap = max_records.min(MAX_SNOW_CONTOUR_WALL_RECORDS);
        let support = self.support_index.get_or_init(||WallSupportIndex::new(self)).as_ref().map_err(Clone::clone)?;
        let tiles = self.contour_tiles(dirty)?;
        let mut result = SnowSimpleContourExtraction {
            rebuilt_tiles: tiles.iter().copied().collect(),
            ..Default::default()
        };
        let s = &self.tile_signs;
        for owner in tiles {
            let kx = owner.x * s.edge;
            let ky = owner.y * s.edge;
            let x0 = kx.max(self.rect.x0) - self.rect.x0 + 1;
            let y0 = ky.max(self.rect.y0) - self.rect.y0 + 1;
            let x1 = (kx + s.edge).min(self.rect.x0 + self.rect.width) - self.rect.x0 + 1;
            let y1 = (ky + s.edge).min(self.rect.y0 + self.rect.height) - self.rect.y0 + 1;
            let class = s
                .get(owner.x, owner.y)
                .ok_or("missing simple contour owner tile")?;
            // Fixed tile-local scratch only: sorted (axis,line,side,tangent)
            // signs, not individual vertex/triangle or GPU wall records.
            let mut edges = BTreeSet::<(bool, u32, bool, u32)>::new();
            let mut edge = |x: u32, y: u32, horizontal: bool| -> Result<(), String> {
                let (nx, ny) = if horizontal { (x, y + 1) } else { (x + 1, y) };
                let a = self
                    .exact_texel(x, y)
                    .ok_or("unrepresented simple contour scalar")?;
                let b = self
                    .exact_texel(nx, ny)
                    .ok_or("unrepresented simple contour neighbor")?;
                if (a == 0) == (b == 0) {
                    return Ok(());
                }
                let ca = self
                    .cell_at_texel(x, y)
                    .ok_or("unrepresented simple contour identity")?;
                let cb = self
                    .cell_at_texel(nx, ny)
                    .ok_or("unrepresented simple contour neighbor identity")?;
                if ca == cb {
                    return Err("aliased simple contour identity".into());
                }
                let (line, tangent) = if horizontal { (y, x) } else { (x, y) };
                if !edges.insert((horizontal, line, a > 0, tangent)) {
                    return Err("duplicate simple contour owner edge".into());
                }
                result.candidate_edges += 1;
                if result.candidate_edges > MAX_SNOW_CONTOUR_EDGES {
                    return Err("simple contour candidate cap exceeded".into());
                }
                Ok(())
            };
            if class == 2 {
                for y in y0..y1 {
                    for x in x0..x1 {
                        if x + 1 < x1 {
                            edge(x, y, false)?;
                        }
                        if y + 1 < y1 {
                            edge(x, y, true)?;
                        }
                    }
                }
            }
            if x1 == self.rect.width + 1 || class == 2 || s.get(owner.x + 1, owner.y) != Some(class)
            {
                for y in y0..y1 {
                    edge(x1 - 1, y, false)?;
                }
            }
            if y1 == self.rect.height + 1
                || class == 2
                || s.get(owner.x, owner.y + 1) != Some(class)
            {
                for x in x0..x1 {
                    edge(x, y1 - 1, true)?;
                }
            }
            if x0 == 1 {
                for y in y0..y1 {
                    edge(0, y, false)?;
                }
            }
            if y0 == 1 {
                for x in x0..x1 {
                    edge(x, 0, true)?;
                }
            }
            let mut runs = edges.into_iter().peekable();
            while let Some((axis, line, positive, first)) = runs.next() {
                let mut last = first;
                while runs.peek().is_some_and(|&(a, l, p, t)| {
                    a == axis && l == line && p == positive && t == last + 1
                }) {
                    last = runs.next().expect("peeked contiguous edge").3;
                }
                support.simple_run(
                    self,
                    owner,
                    axis,
                    line,
                    first,
                    last,
                    positive,
                    cap,
                    &mut result.records,
                )?;
            }
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        preview_streaming_mesh::build_chunk_mesh,
        streaming::{ChunkId, ChunkLod},
        terrain::ForestTerrain,
    };
    fn geometry(terrain: &ForestTerrain, grid: ChunkGrid, id: ChunkId) -> ChunkGeometry {
        let spec = ChunkMeshSpec::new(id, grid, ChunkLod::Near, 8, [8; 4]).unwrap();
        build_chunk_mesh(terrain, grid, spec).unwrap()
    }
    fn check_bytes(page: &SnowHeightfieldPage, frost: &FrostSurface) {
        let [w, h] = page.texture_dimensions();
        assert_eq!(page.texels.len(), (w * h) as usize);
        for y in 0..h {
            for x in 0..w {
                let c = page
                    .cell_at_texel(x, y)
                    .expect("represented exact canonical identity");
                assert_eq!(page.exact_texel(x, y), frost.frost_cell(c));
            }
        }
        assert!(page.exact_texel(w, 0).is_none());
    }
    #[test]
    fn exact_mixed_mask_thin_positive_and_dirty_revision_keep_original_support() {
        let terrain = ForestTerrain::new(72, 2000.).unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        let g = geometry(&terrain, grid, grid.cell_for(DVec3::Z).unwrap());
        let n = 4096;
        let mut frost = FrostSurface::new_compact(2000., n).unwrap();
        let rect = SnowHeightfieldRect::for_chunk(g.spec, n).unwrap();
        let c = FrostCell {
            face: rect.face,
            x: rect.x0 + rect.width / 2,
            y: rect.y0 + rect.height / 2,
        };
        let thin = FrostCell { x: c.x + 1, ..c };
        frost
            .apply_disc(frost.cell_direction(c).unwrap(), 0.001, FULL_FROST)
            .unwrap();
        frost
            .apply_disc(frost.cell_direction(thin).unwrap(), 0.001, FULL_FROST - 1)
            .unwrap();
        let mut page = SnowHeightfieldPage::build_full_chunk(&g, &frost, 4).unwrap();
        check_bytes(&page, &frost);
        let at = |c: FrostCell| (c.x - rect.x0 + 1, c.y - rect.y0 + 1);
        let (x, y) = at(c);
        let (tx, ty) = at(thin);
        assert_eq!(page.exact_texel(x, y), Some(0));
        assert_eq!(page.exact_texel(tx, ty), Some(1));
        assert_eq!(page.mesh.indices, g.earth.indices);
        for (a, b) in page.mesh.vertices.iter().zip(&g.earth.vertices) {
            assert_eq!(a.body_position, b.body_position);
            assert_eq!(a.body_normal, b.body_normal);
            assert_eq!(a.direction, b.direction);
            assert!(a.uv0.iter().all(|&u| (0.0..=1.0).contains(&u)));
        }
        let previous = page.mesh.clone();
        let delta = frost
            .apply_disc(frost.cell_direction(thin).unwrap(), 0.001, 1)
            .unwrap();
        let keys = delta
            .changed_tiles
            .iter()
            .map(|t| t.key)
            .collect::<Vec<_>>();
        let uploads = page.refresh_dirty_tiles(&frost, &keys, 5).unwrap();
        assert!(!uploads.is_empty());
        assert_eq!(page.revision, 5);
        assert_eq!(page.mesh, previous);
        assert_eq!(page.exact_texel(tx, ty), Some(0));
        let rebuilt = SnowHeightfieldPage::build_full_chunk(&g, &frost, 5).unwrap();
        assert_eq!(page.texels, rebuilt.texels);
        check_bytes(&page, &frost);
        assert!(page.refresh_dirty_tiles(&frost, &[], 5).is_err());
    }
    #[test]
    fn exact_contour_records_split_actual_support_and_replace_dirty_owner_tiles() {
        let terrain = ForestTerrain::new(72, 2000.).unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        let g = geometry(&terrain, grid, grid.cell_for(DVec3::Z).unwrap());
        let mut frost = FrostSurface::new_compact(2000., 4096).unwrap();
        let rect = SnowHeightfieldRect::for_chunk(g.spec, frost.face_resolution()).unwrap();
        let c = FrostCell {
            face: rect.face,
            x: rect.x0 + rect.width / 2,
            y: rect.y0 + rect.height / 2,
        };
        let thin = FrostCell { x: c.x + 1, ..c };
        frost
            .apply_disc(frost.cell_direction(c).unwrap(), 0.001, FULL_FROST)
            .unwrap();
        frost
            .apply_disc(frost.cell_direction(thin).unwrap(), 0.001, FULL_FROST - 1)
            .unwrap();
        let mut page = SnowHeightfieldPage::build_full_chunk(&g, &frost, 1).unwrap();
        let full = page
            .extract_contour_walls(None, MAX_SNOW_CONTOUR_WALL_RECORDS)
            .unwrap();
        assert_eq!(full.candidate_edges, 4);
        assert!(full.records.len() >= 4);
        assert!(page.extract_contour_walls(None, 0).is_err());
        let verify = |page: &SnowHeightfieldPage, records: &[SnowContourWallRecord]| {
            let mut segments = BTreeMap::<(FrostCell, FrostCell), f64>::new();
            for r in records {
                assert_eq!(
                    page.cell_at_texel(r.positive_texel[0], r.positive_texel[1]),
                    Some(r.positive)
                );
                assert_eq!(
                    page.cell_at_texel(r.zero_texel[0], r.zero_texel[1]),
                    Some(r.zero)
                );
                assert!(
                    page.exact_texel(r.positive_texel[0], r.positive_texel[1])
                        .unwrap()
                        > 0
                );
                assert_eq!(page.exact_texel(r.zero_texel[0], r.zero_texel[1]), Some(0));
                assert_eq!(
                    r.support,
                    page.mesh.indices
                        [r.source_triangle as usize * 3..r.source_triangle as usize * 3 + 3]
                );
                let point = |weights: [f32; 3]| {
                    assert!(weights.iter().all(|&w| w >= 0.));
                    assert!((weights.iter().sum::<f32>() - 1.).abs() < 1e-6);
                    // Interpolate relative to first source to avoid large
                    // absolute-f32 cancellation in the proof itself.
                    let p = r
                        .support
                        .map(|id| page.mesh.vertices[id as usize].body_position);
                    let q = p[0]
                        + (p[1] - p[0]) * f64::from(weights[1])
                        + (p[2] - p[0]) * f64::from(weights[2]);
                    let (uv, _) = chart_uv(page.rect, page.resolution, q).unwrap();
                    DVec2::new(
                        uv[0] * f64::from(page.rect.width) + f64::from(page.rect.x0),
                        uv[1] * f64::from(page.rect.height) + f64::from(page.rect.y0),
                    )
                };
                let a = point(r.bary_a);
                let b = point(r.bary_b);
                let p = DVec2::new(f64::from(r.positive.x) + 0.5, f64::from(r.positive.y) + 0.5);
                assert!(
                    (b - a).perp_dot(p - a) > 0.,
                    "positive is left of outward chart edge"
                );
                if r.positive.x != r.zero.x {
                    let x = f64::from(r.positive.x.max(r.zero.x));
                    assert!((a.x - x).abs() < 2e-5 && (b.x - x).abs() < 2e-5);
                } else {
                    let y = f64::from(r.positive.y.max(r.zero.y));
                    assert!((a.y - y).abs() < 2e-5 && (b.y - y).abs() < 2e-5);
                }
                *segments.entry((r.positive, r.zero)).or_default() += a.distance(b);
            }
            for (pair, len) in segments {
                assert!(
                    (len - 1.).abs() < 2e-5,
                    "missing/duplicate split {pair:?} {len}"
                );
            }
        };
        verify(&page, &full.records);
        let delta = frost
            .apply_disc(frost.cell_direction(thin).unwrap(), 0.001, 1)
            .unwrap();
        let dirty = delta
            .changed_tiles
            .iter()
            .map(|t| t.key)
            .collect::<Vec<_>>();
        page.refresh_dirty_tiles(&frost, &dirty, 2).unwrap();
        let local = page
            .extract_contour_walls(Some(&dirty), MAX_SNOW_CONTOUR_WALL_RECORDS)
            .unwrap();
        let complete = page
            .extract_contour_walls(None, MAX_SNOW_CONTOUR_WALL_RECORDS)
            .unwrap();
        assert_eq!(complete.candidate_edges, 6);
        verify(&page, &complete.records);
        let mut by_tile = BTreeMap::<FrostTileKey, Vec<SnowContourWallRecord>>::new();
        for r in full.records {
            by_tile.entry(r.owner_tile).or_default().push(r);
        }
        for tile in &local.rebuilt_tiles {
            by_tile.remove(tile);
        }
        for r in local.records {
            by_tile.entry(r.owner_tile).or_default().push(r);
        }
        let mut reference = BTreeMap::<FrostTileKey, Vec<SnowContourWallRecord>>::new();
        for r in complete.records {
            reference.entry(r.owner_tile).or_default().push(r);
        }
        assert_eq!(by_tile, reference);
        assert!(local.rebuilt_tiles.len() <= 9);
    }

    #[test]
    fn exact_positive_zero_cube_edge_has_one_chart_owner() {
        let terrain = ForestTerrain::new(73, 2000.).unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        let aid = grid.cell_for(DVec3::new(1., 0.071, -0.999)).unwrap();
        let bid = grid.neighbor(aid, ChunkEdge::VMin).unwrap();
        let ga = geometry(&terrain, grid, aid);
        let gb = geometry(&terrain, grid, bid);
        let mut frost = FrostSurface::new_compact(2000., 4096).unwrap();
        let rect = SnowHeightfieldRect::for_chunk(ga.spec, frost.face_resolution()).unwrap();
        assert_eq!(rect.face, FrostFace::PosX);
        assert_eq!(rect.x0 + rect.width, frost.face_resolution());
        let c = FrostCell {
            face: rect.face,
            x: frost.face_resolution() - 1,
            y: rect.y0 + rect.height / 2,
        };
        frost
            .apply_disc(frost.cell_direction(c).unwrap(), 0.001, FULL_FROST)
            .unwrap();
        let a = SnowHeightfieldPage::build_full_chunk(&ga, &frost, 1).unwrap();
        let b = SnowHeightfieldPage::build_full_chunk(&gb, &frost, 1).unwrap();
        let aw = a
            .extract_contour_walls(None, MAX_SNOW_CONTOUR_WALL_RECORDS)
            .unwrap();
        let bw = b
            .extract_contour_walls(None, MAX_SNOW_CONTOUR_WALL_RECORDS)
            .unwrap();
        let cross = |r: &&SnowContourWallRecord| r.positive.face != r.zero.face;
        let records = aw.records.iter().filter(cross).collect::<Vec<_>>();
        assert!(!records.is_empty());
        assert!(bw.records.iter().filter(cross).next().is_none());
        for r in records {
            assert_eq!(r.zero, c);
            assert_eq!(r.positive.face, b.rect.face);
        }
    }

    #[test]
    fn actual_cube_seam_reciprocal_gutters_and_pair_support() {
        let terrain = ForestTerrain::new(73, 2000.).unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        let a = grid.cell_for(DVec3::new(1., 0.071, -0.999)).unwrap();
        let edge = ChunkEdge::VMin;
        let b = grid.neighbor(a, edge).unwrap();
        let back = grid.reciprocal_edge(a, b).unwrap();
        let ga = geometry(&terrain, grid, a);
        let gb = geometry(&terrain, grid, b);
        let mut frost = FrostSurface::new_compact(2000., 4096).unwrap();
        let dir = FrostFace::PosX.direction(1., 0.071);
        frost.apply_disc(dir, 3.8, 170).unwrap();
        let a = SnowHeightfieldPage::build_full_chunk(&ga, &frost, 7).unwrap();
        let b = SnowHeightfieldPage::build_full_chunk(&gb, &frost, 7).unwrap();
        assert_ne!(a.rect.face, b.rect.face);
        check_bytes(&a, &frost);
        check_bytes(&b, &frost);
        assert!(a.seam_matches(&b, edge, back));
        assert!(b.seam_matches(&a, back, edge));
        assert!(!a.pristine_boundary.iter().all(|&p| p));
        let mut corrupt = b.clone();
        let needed = corrupt.required_edge_texels(back).unwrap();
        let (w, h) = (corrupt.rect.width + 2, corrupt.rect.height + 2);
        'outer: for y in 0..h {
            for x in 0..w {
                let c = corrupt.cell_at_texel(x, y).unwrap();
                if needed.contains_key(&c) {
                    let i = (y * w + x) as usize;
                    corrupt.texels[i] ^= 1;
                    break 'outer;
                }
            }
        }
        assert!(!a.seam_matches(&corrupt, edge, back));
    }
    #[test]
    fn simplified_runs_merge_exact_current_signs_and_rebuild_only_local_owners() {
        let terrain = ForestTerrain::new(72, 2000.).unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        let g = geometry(&terrain, grid, grid.cell_for(DVec3::Z).unwrap());
        let mut frost = FrostSurface::new_compact(2000., 4096).unwrap();
        let rect = SnowHeightfieldRect::for_chunk(g.spec, frost.face_resolution()).unwrap();
        let e = frost.tile_edge();
        let c = FrostCell {
            face: rect.face,
            x: (rect.x0 + rect.width / 2) / e * e + 3,
            y: (rect.y0 + rect.height / 2) / e * e + 3,
        };
        for dx in 0..3 {
            let p = FrostCell { x: c.x + dx, ..c };
            frost
                .apply_disc(frost.cell_direction(p).unwrap(), 0.001, FULL_FROST)
                .unwrap();
        }
        // Repeated overlapping heat cannot generate duplicate wall records.
        frost
            .apply_disc(frost.cell_direction(c).unwrap(), 0.001, FULL_FROST)
            .unwrap();
        let thin = FrostCell { y: c.y + 1, ..c };
        frost
            .apply_disc(frost.cell_direction(thin).unwrap(), 0.001, FULL_FROST - 1)
            .unwrap();
        let mut page = SnowHeightfieldPage::build_full_chunk(&g, &frost, 1).unwrap();
        let compare = |page: &SnowHeightfieldPage| {
            let exact = page
                .extract_contour_walls(None, MAX_SNOW_CONTOUR_WALL_RECORDS)
                .unwrap();
            let simple = page
                .extract_simple_edges(None, MAX_SNOW_CONTOUR_WALL_RECORDS)
                .unwrap();
            assert_eq!(simple.candidate_edges, exact.candidate_edges);
            let expected = exact
                .records
                .iter()
                .map(|r| (r.positive, r.zero))
                .collect::<BTreeSet<_>>();
            let mut actual = BTreeSet::new();
            for run in &simple.records {
                assert!(
                    run.length > 0 && [1, -1].contains(&run.tangent_step) && run.tangent_axis <= 1
                );
                assert!(
                    run.body_a.is_finite()
                        && run.body_b.is_finite()
                        && run.body_a.distance_squared(run.body_b) > 0.
                );
                assert!(
                    (run.normal_a.length_squared() - 1.).abs() < 1e-8
                        && (run.normal_b.length_squared() - 1.).abs() < 1e-8
                );
                for i in 0..run.length {
                    let mut p = run.positive_texel;
                    let mut z = run.zero_texel;
                    let a = run.tangent_axis as usize;
                    p[a] = (i64::from(p[a]) + i64::from(run.tangent_step) * i64::from(i)) as u32;
                    z[a] = (i64::from(z[a]) + i64::from(run.tangent_step) * i64::from(i)) as u32;
                    assert!(page.exact_texel(p[0], p[1]).unwrap() > 0);
                    assert_eq!(page.exact_texel(z[0], z[1]), Some(0));
                    assert!(
                        actual.insert((
                            page.cell_at_texel(p[0], p[1]).unwrap(),
                            page.cell_at_texel(z[0], z[1]).unwrap()
                        )),
                        "duplicate canonical run edge"
                    );
                }
            }
            assert_eq!(actual, expected);
            simple
        };
        let first = compare(&page);
        assert_eq!(first.candidate_edges, 8);
        assert_eq!(first.records.len(), 4);
        assert!(page.extract_simple_edges(None, 1).is_err());
        let next = FrostCell { x: c.x + 3, ..c };
        let delta = frost
            .apply_disc(frost.cell_direction(next).unwrap(), 0.001, FULL_FROST)
            .unwrap();
        let dirty = delta
            .changed_tiles
            .iter()
            .map(|t| t.key)
            .collect::<Vec<_>>();
        page.refresh_dirty_tiles(&frost, &dirty, 2).unwrap();
        let local = page
            .extract_simple_edges(Some(&dirty), MAX_SNOW_CONTOUR_WALL_RECORDS)
            .unwrap();
        let full = compare(&page);
        assert_eq!(full.candidate_edges, 10);
        assert_eq!(full.records.len(), 4);
        assert!(local.rebuilt_tiles.len() <= 9);
        let mut rebuilt = first
            .records
            .into_iter()
            .filter(|r| !local.rebuilt_tiles.contains(&r.owner_tile))
            .collect::<Vec<_>>();
        rebuilt.extend(local.records);
        assert_eq!(rebuilt, full.records);
    }

    #[test]
    fn simple_wall_top_uses_fixed_displaced_support_not_independent_boundary_sample() {
        let terrain = ForestTerrain::new(72, 2000.).unwrap();
        let grid = ChunkGrid::new(56).unwrap();
        let g = geometry(&terrain, grid, grid.cell_for(DVec3::Z).unwrap());
        let mut frost = FrostSurface::new_compact(2000., 4096).unwrap();
        let rect = SnowHeightfieldRect::for_chunk(g.spec, frost.face_resolution()).unwrap();
        let c = FrostCell {
            face: rect.face,
            x: rect.x0 + rect.width / 2 + 2,
            y: rect.y0 + rect.height / 2 + 2,
        };
        frost
            .apply_disc(frost.cell_direction(c).unwrap(), 0.001, FULL_FROST)
            .unwrap();
        let page = SnowHeightfieldPage::build_full_chunk(&g, &frost, 1).unwrap();
        let frame =
            LocalFrame::from_axes(g.chunk_origin_body, DVec3::X, DVec3::Y, DVec3::Z).unwrap();
        let vertices = page.simple_displaced_vertices(frame, 0.15).unwrap();
        let runs = page
            .extract_simple_edges(None, MAX_SNOW_CONTOUR_WALL_RECORDS)
            .unwrap();
        assert!(!runs.records.is_empty());
        let c_uv = [
            (f64::from(c.x - rect.x0) + 0.5) / f64::from(rect.width),
            (f64::from(c.y - rect.y0) + 0.5) / f64::from(rect.height),
        ]
        .map(|v| v as f32);
        assert!(page.simple_vertex_fraction(c_uv).unwrap() < 1e-4);
        let mut corrected = false;
        for r in runs.records {
            let tops = r.interpolated_tops(&vertices).unwrap();
            // Actual supported fixed vertex interpolation differs from the
            // old direct boundary-height sample on this thin local opening.
            let direct = (r.body_a - g.chunk_origin_body).as_vec3()
                + r.normal_a.as_vec3()
                    * 0.003_f32.max(0.15 * page.simple_vertex_fraction(r.uv_a).unwrap());
            corrected |= tops[0].distance(direct) > 0.01;
            let weights = r.weights_a;
            assert!((weights.iter().sum::<f32>() - 1.).abs() < 1e-6);
            let ids = r.support_a;
            assert_eq!(
                tops[0],
                vertices[ids[0] as usize] * weights[0]
                    + vertices[ids[1] as usize] * weights[1]
                    + vertices[ids[2] as usize] * weights[2]
            );
        }
        assert!(
            corrected,
            "fixture must expose the old mismatched local wall top"
        );
    }

    #[test]
    fn live_boundary_certificate_checks_actual_padded_halo_not_interior_samples() {
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(DVec3::new(0.06, 0.07, 1.)).unwrap();
        let spec = ChunkMeshSpec::new(id, grid, ChunkLod::Near, 32, [32; 4]).unwrap();
        let mut frost = FrostSurface::new_compact(2000., 262144).unwrap();
        let rect = SnowHeightfieldRect::for_chunk(spec, frost.face_resolution()).unwrap();
        assert_eq!(certify_live_pilot_boundary(rect, &frost), Ok(()));
        let center = FrostCell {
            face: rect.face,
            x: rect.x0 + rect.width / 2,
            y: rect.y0 + rect.height / 2,
        };
        // An actual mixed interior is allowed; this is boundary proof, not
        // a shortcut saying the complete heightfield is unmodified.
        frost
            .apply_disc(frost.cell_direction(center).unwrap(), 0.001, 1)
            .unwrap();
        assert_eq!(frost.frost_cell(center), Some(FULL_FROST - 1));
        assert_eq!(certify_live_pilot_boundary(rect, &frost), Ok(()));
        let edge = FrostCell {
            x: rect.x0,
            ..center
        };
        let halo = FrostCell {
            x: rect.x0 - 2,
            ..center
        };
        assert_eq!(frost.frost_cell(edge), Some(FULL_FROST));
        // A single actual positive reduction *outside* the one-cell texture
        // gutter invalidates the conservative shoulder band. The visible
        // exact boundary sample is still fully frozen, so sample-only gates
        // would falsely lease this chunk.
        frost
            .apply_disc(frost.cell_direction(halo).unwrap(), 0.001, 1)
            .unwrap();
        assert_eq!(frost.frost_cell(halo), Some(FULL_FROST - 1));
        assert_eq!(frost.frost_cell(edge), Some(FULL_FROST));
        assert!(certify_live_pilot_boundary(rect, &frost).is_err());
        assert!(
            certify_live_pilot_boundary(SnowHeightfieldRect { width: 0, ..rect }, &frost).is_err()
        );
    }

    #[test]
    fn live_boundary_certificate_never_claims_unpaired_actual_cube_seam() {
        let grid = ChunkGrid::new(56).unwrap();
        let id = grid.cell_for(DVec3::new(1., 0.071, -0.999)).unwrap();
        let spec = ChunkMeshSpec::new(id, grid, ChunkLod::Near, 32, [32; 4]).unwrap();
        let mut frost = FrostSurface::new_compact(2000., 262144).unwrap();
        let rect = SnowHeightfieldRect::for_chunk(spec, frost.face_resolution()).unwrap();
        assert_eq!(rect.face, FrostFace::PosX);
        assert_eq!(rect.x0 + rect.width, frost.face_resolution());
        // Even a truly clean cube seam cannot be admitted as a single page
        // with a same-face CPU neighbor proof.
        assert!(certify_live_pilot_boundary(rect, &frost).is_err());
        let n = f64::from(frost.face_resolution());
        let v = -1. + 2. * (f64::from(rect.y0 + rect.height / 2) + 0.5) / n;
        let neighbor = frost.cell_at(rect.face.direction(1. + 1. / n, v)).unwrap();
        assert_ne!(neighbor.face, rect.face);
        frost
            .apply_disc(frost.cell_direction(neighbor).unwrap(), 0.001, 1)
            .unwrap();
        assert_eq!(frost.frost_cell(neighbor), Some(FULL_FROST - 1));
        assert!(certify_live_pilot_boundary(rect, &frost).is_err());
    }

    #[test]
    fn native_medium_pair_is_bounded_and_large_fails_closed() {
        let grid = ChunkGrid::new(56).unwrap();
        let a = grid.cell_for(DVec3::Z).unwrap();
        let b = grid.neighbor(a, ChunkEdge::UMax).unwrap();
        let spec = |id| ChunkMeshSpec::new(id, grid, ChunkLod::Near, 32, [32; 4]).unwrap();
        let a = SnowHeightfieldRect::for_chunk(spec(a), 262144).unwrap();
        let b = SnowHeightfieldRect::for_chunk(spec(b), 262144).unwrap();
        assert!(SnowHeightfieldPage::pair_fits(a, b));
        assert!(a.byte_len().unwrap() + b.byte_len().unwrap() < SNOW_HEIGHTFIELD_PAIR_MAX_BYTES);
        assert!(
            SnowHeightfieldRect::for_chunk(spec(grid.cell_for(DVec3::Z).unwrap()), 1048576)
                .is_err()
        );
    }
}
