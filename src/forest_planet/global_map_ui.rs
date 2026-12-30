//! E265 native read-only globe map overlay. The caller owns focus/input and
//! paired host/guest state. Reuses existing Cozy HUD palette/icons/Fira fonts;
//! only a transient texture of actual map geometry is generated in memory.
use crate::{
    global_map_adapter::{
        FROST_ICON_ID, GlobalMapAdapter, GlobalMapFrame, HOMEBASE_ICON_ID, MAP_ICON_ID, MapBearing,
        MapFrostProbe, MapPlayerPose,
    },
    layout::{RoadKind, RoadSegment, VillageId},
    progression::{AreaUnits,ProgressWorldId},
    thaw::FrostSurface,
};
use bevy::{
    asset::{LoadState, RenderAssetUsages},
    math::DVec3,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

// Exact values from existing Cozy FieldHud / fleet HUD, not a separate theme.
const INK: [u8; 4] = [23, 61, 66, 255];
const PAPER: [u8; 4] = [255, 241, 207, 255];
const SEA: [u8; 4] = [213, 232, 217, 255];
const MUTED: [u8; 4] = [66, 90, 81, 255];
const RUST: [u8; 4] = [126, 65, 41, 255];
const GOLD: [u8; 4] = [249, 194, 115, 255];
const MINT: [u8; 4] = [168, 229, 199, 255];
const W: u32 = 768;
const H: u32 = 384;
const R: f64 = 172.;
// Preserve the original small/legacy map pixels exactly. Dense actual
// E289 layouts may use the adapter's full already-validated graph bound.
const LEGACY_DRAW_ROADS: usize = 16_384;
const MAX_DENSE_SOURCE_ROADS: usize = 6 * 128 * 128 * 4;
const MAP_PIXELS: usize = W as usize * H as usize;
// layout::inspect_edge limits each actual short spherical road arc to
// 0.4 radians. Orthographic projection is non-expansive, so even after
// rounding both endpoints an individual clipped segment is at most 72 px.
const MAX_DENSE_SEGMENT_PIXELS: i32 = 72;
const UPDATE_S: f32 = 0.25;
fn color(c: [u8; 4]) -> Color {
    Color::srgb_u8(c[0], c[1], c[2])
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Default)]
pub enum MapUiLanguage {
    #[default]
    German,
    English,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapOverlayLayout {
    pub panel: Vec2,
    pub map_origin: Vec2,
    pub map_size: Vec2,
}
impl MapOverlayLayout {
    /// Existing HUD safe margin of 16px; logical not physical/DPI size.
    pub fn for_viewport(view: Vec2) -> Result<Self, String> {
        if !view.is_finite() || view.x < 640. || view.y < 420. {
            return Err("map viewport below supported safe layout".into());
        }
        let width = (view.x - 32.).min(1120.);
        let map_h = (view.y - 32. - 230.).min((width - 32.) / 2.).min(400.);
        let map_size = Vec2::new(map_h * 2., map_h);
        Ok(Self {
            panel: Vec2::new(width, map_h + 230.),
            map_origin: Vec2::new((width - map_size.x) / 2., 99.),
            map_size,
        })
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapUiMarker {
    pub id: VillageId,
    pub pixel: Vec2,
    pub restored: bool,
    pub has_remaining:bool,
    pub homebase: bool,
    pub nearest: bool,
}
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapRasterStats {
    pub road_segments: usize,
    pub thaw_probes: usize,
    pub marker_count: usize,
    pub restored_markers: usize,
}
/// The exact verified frame used to generate the currently displayed map.
/// Private so a caller cannot substitute a camera or guessed heading.
#[derive(Clone,Copy,Debug,PartialEq)]
struct MapRasterProjection{
    world:ProgressWorldId,
    source:u64,
    pose:MapPlayerPose,
}
impl MapRasterProjection{
    fn matches(self,frame:&GlobalMapFrame)->bool{
        self.world==frame.story.world&&self.source==frame.source_sequence
            &&MapPlayerPose::new(frame.player.direction,frame.player.heading).is_ok_and(|p|p==self.pose)
    }
    fn direction_at(self,uv:Vec2)->Option<DVec3>{
        if !uv.is_finite()||uv.x<0.||uv.y<0.||uv.x>1.||uv.y>1.{return None;}
        let pixel=uv.as_dvec2()*DVec2::new(f64::from(W),f64::from(H));
        // Two disjoint orthographic discs, not a clickable rectangle.
        // The inverse of the actual raster orientation keeps the body
        // direction stable through floating origin, heading and reproject.
        Hemisphere::pair(self.pose).into_iter().find_map(|h|h.unproject(pixel))
    }
}
/// Local UI-only annotation. Not a world object, VillageId, story progress,
/// action receipt, network message or paid/saved gameplay state.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct LocalMapPing{
    world:ProgressWorldId,
    direction:DVec3,
}
impl LocalMapPing{
    pub fn direction(self)->DVec3{self.direction}

    /// Bind an already confirmed body-space target to this session's map.
    pub(crate) fn partner(adapter: &GlobalMapAdapter, point: DVec3) -> Option<Self> {
        Some(Self {
            world: adapter.world(),
            direction: point.try_normalize().filter(|d| d.is_finite())?,
        })
    }
}
pub struct MapRaster {
    projection:MapRasterProjection,
    pub pixels: Vec<u8>,
    pub markers: Vec<MapUiMarker>,
    /// Standalone selected Homebase marker(s) on the visible hemispheres.
    /// Separate from village clicks, progress counts and story identity.
    pub standalone_homebase_pixels:Vec<Vec2>,
    pub stats: MapRasterStats,
}
impl MapRaster {
    pub fn marker_at(&self, uv: Vec2) -> Option<VillageId> {
        if !uv.is_finite() || uv.x < 0. || uv.y < 0. || uv.x > 1. || uv.y > 1. {
            return None;
        }
        let p = uv * Vec2::new(W as f32, H as f32);
        if self.standalone_homebase_pixels.iter().any(|q|(p-*q).abs().max_element()<=5.){
            return None; // standalone base has no village click ID
        }
        self.markers
            .iter()
            .filter_map(|m| {
                let d = m.pixel.distance_squared(p);
                (d <= 144.).then_some((d, m.id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
            .map(|(_, id)| id)
    }
}
#[derive(Clone, Copy)]
struct Hemisphere {
    front: DVec3,
    up: DVec3,
    right: DVec3,
    center: DVec2,
}
use bevy::math::DVec2;
impl Hemisphere {
    fn pair(p: MapPlayerPose) -> [Self; 2] {
        let right = p.heading.cross(p.direction);
        [
            Self {
                front: p.direction,
                up: p.heading,
                right,
                center: DVec2::new(W as f64 / 4., H as f64 / 2.),
            },
            Self {
                front: -p.direction,
                up: p.heading,
                right: -right,
                center: DVec2::new(W as f64 * 0.75, H as f64 / 2.),
            },
        ]
    }
    fn visible(self, p: DVec3) -> bool {
        self.front.dot(p) >= -1e-12
    }
    fn project(self, p: DVec3) -> DVec2 {
        self.center + DVec2::new(p.dot(self.right), -p.dot(self.up)) * R
    }
    fn unproject(self,pixel:DVec2)->Option<DVec3>{
        let q=(pixel-self.center)/R;
        let r2=q.length_squared();
        if !r2.is_finite()||r2>1.{return None;}
        let front=(1.-r2).sqrt();
        (self.front*front+self.right*q.x-self.up*q.y).try_normalize().filter(|d|d.is_finite())
    }
    /// Clip short actual spherical E244 arc at hemisphere horizon, instead
    /// of drawing a chord across the projection or connecting the two discs.
    fn segment(self, a: DVec3, b: DVec3) -> Option<(DVec2, DVec2)> {
        let av = self.visible(a);
        let bv = self.visible(b);
        if !av && !bv {
            return None;
        }
        if av && bv {
            return Some((self.project(a), self.project(b)));
        }
        let (mut front, mut back) = if av { (a, b) } else { (b, a) };
        for _ in 0..28 {
            let mid = (front + back).try_normalize()?;
            if self.visible(mid) {
                front = mid
            } else {
                back = mid
            }
        }
        let front_end = self.project(if av { a } else { b });
        let edge = self.project(front);
        Some((front_end, edge))
    }
    /// Dense paths need no repeated great-circle bisection. The positive
    /// chord combination lands in the plane of this exact short arc and on
    /// the horizon; normalizing preserves the same spherical intersection.
    /// Both real endpoints on the rear side never create a visible edge.
    fn dense_segment(self,a:DVec3,b:DVec3)->Option<(DVec2,DVec2)>{
        let da=self.front.dot(a);let db=self.front.dot(b);
        let av=da>=-1e-12;let bv=db>=-1e-12;
        if !av&&!bv{return None;}
        if av&&bv{return Some((self.project(a),self.project(b)));}
        let (front,back,df,dk)=if av{(a,b,da,db)}else{(b,a,db,da)};
        // The visibility tolerance is deliberately the legacy convention.
        let edge=if df<=0.{front}else{(front*(-dk)+back*df).try_normalize()?};
        Some((self.project(front),self.project(edge)))
    }
}
/// Packed actual projected segment, never a graph shortcut or join between
/// different edges. Pixel endpoint IDs fit 19 bits each. Kind 0 is Country
/// Lane, so sorting by this key keeps its priority for an identical pair.
fn dense_pixel_index(p:DVec2)->Result<usize,String>{
    if !p.is_finite(){return Err("non-finite dense map road projection".into());}
    let (x,y)=(p.x.round(),p.y.round());
    if x<0.||x>=f64::from(W)||y<0.||y>=f64::from(H){
        return Err("dense map road lies outside the projection".into());
    }
    Ok(y as usize*W as usize+x as usize)
}
fn dense_segment_key(a:DVec2,b:DVec2,kind:RoadKind)->Result<u64,String>{
    let a=dense_pixel_index(a)?;let b=dense_pixel_index(b)?;
    let xy=|p:usize|((p%W as usize)as i32,(p/W as usize)as i32);
    let ((ax,ay),(bx,by))=(xy(a),xy(b));
    if (ax-bx).abs().max((ay-by).abs())>MAX_DENSE_SEGMENT_PIXELS{
        return Err("dense map segment exceeds actual short road arc bound".into());
    }
    let low=a.min(b) as u64;let high=a.max(b) as u64;
    let foot=match kind{RoadKind::CountryLane=>0,RoadKind::Footpath=>1};
    Ok(((low*MAP_PIXELS as u64+high)<<1)|foot)
}
fn stamp_dense_pixel(mask:&mut [u8],x:i32,y:i32,class:u8){
    if x>=0&&y>=0&&x<W as i32&&y<H as i32{
        let at=y as usize*W as usize+x as usize;
        mask[at]=mask[at].max(class);
    }
}
fn draw_dense_segment(mask:&mut [u8],key:u64){
    let pair=key>>1;
    let low=(pair/MAP_PIXELS as u64)as usize;let high=(pair%MAP_PIXELS as u64)as usize;
    let (mut x,mut y)=((low%W as usize)as i32,(low/W as usize)as i32);
    let (end_x,end_y)=((high%W as usize)as i32,(high/W as usize)as i32);
    let class=if key&1==0{2}else{1}; // immutable Country Lane precedence
    let dx=(end_x-x).abs();let dy=-(end_y-y).abs();
    let sx=if x<end_x{1}else{-1};let sy=if y<end_y{1}else{-1};
    let mut error=dx+dy;
    // Integer Bresenham over one actual rounded, horizon-clipped segment.
    // The exact segment's footprint is unioned into a fixed pixel mask, not
    // shortened, thickened into a new route, or bridged to another edge.
    loop{
        stamp_dense_pixel(mask,x,y,class);
        if class==2{
            for (ox,oy) in [(-1,0),(1,0),(0,-1),(0,1)]{stamp_dense_pixel(mask,x+ox,y+oy,class);}
        }
        if x==end_x&&y==end_y{break;}
        let twice=2*error;
        if twice>=dy{error+=dy;x+=sx;}
        if twice<=dx{error+=dx;y+=sy;}
    }
}
#[derive(Clone,Copy,Debug,PartialEq)]
struct DenseRoadKey{
    world:ProgressWorldId,pose:MapPlayerPose,adapter_address:usize,roads_address:usize,roads_len:usize,
}
impl DenseRoadKey{
    fn new(adapter:&GlobalMapAdapter,pose:MapPlayerPose)->Self{
        // Non-dereferenced addresses are a witness of this one immutable
        // live adapter instance and its private road allocation. The native
        // controller owns it until session teardown, and closes/resets this
        // map before replacement. Cache never survives a close/reopen.
        let roads=adapter.roads();
        Self{world:adapter.world(),pose,adapter_address:adapter as *const GlobalMapAdapter as usize,
            roads_address:roads.as_ptr() as usize,roads_len:roads.len()}
    }
}
struct DenseRoadLayer{key:DenseRoadKey,pixels:Box<[u8]>,visible_edges:usize}
impl DenseRoadLayer{
    fn build(adapter:&GlobalMapAdapter,pose:MapPlayerPose)->Result<Self,String>{
        let (pixels,visible_edges)=project_dense_roads(adapter.roads(),pose)?;
        Ok(Self{key:DenseRoadKey::new(adapter,pose),pixels,visible_edges})
    }
    fn paint_hemisphere(&self,data:&mut [u8],h:Hemisphere){
        // Front/back discs occupy separate halves. Keep the existing paint
        // order: roads above thaw samples, beneath all actual village markers.
        let side=if h.center.x<f64::from(W)/2.{0}else{W as usize/2};
        for y in 0..H as usize{
            let begin=y*W as usize+side;
            for (offset,&class) in self.pixels[begin..begin+W as usize/2].iter().enumerate(){
                let colour=match class{1=>MUTED,2=>RUST,_=>continue};
                let at=(begin+offset)*4;data[at..at+4].copy_from_slice(&colour);
            }
        }
    }
}
fn project_dense_roads(roads:&[RoadSegment],pose:MapPlayerPose)->Result<(Box<[u8]>,usize),String>{
    // Adapter's actual graph is already bounded. Each edge has at most two
    // hemisphere parts: <=786,432 packed u64s (~6 MiB temporary), and the
    // retained coverage is exactly 768x384 bytes (~288 KiB), independent of
    // planet ice raster or travel range. No arbitrary truncation/sampling.
    if roads.len()>MAX_DENSE_SOURCE_ROADS{return Err("dense map road geometry exceeds actual adapter bound".into());}
    let mut keys=Vec::with_capacity(2*roads.len());
    let hemis=Hemisphere::pair(pose);
    let min_dot=0.4_f64.cos()-1e-10;
    for road in roads{
        if !road.start.is_finite()||!road.end.is_finite()
            ||!road.start.is_normalized()||!road.end.is_normalized()
            ||road.start.dot(road.end)<min_dot{
            return Err("foreign dense map short road arc".into());
        }
        for h in hemis{
            if let Some((a,b))=h.dense_segment(road.start,road.end){
                keys.push(dense_segment_key(a,b,road.kind)?);
            }
        }
    }
    let visible_edges=keys.len(); // still count every real visible edge/part
    keys.sort_unstable();
    keys.dedup_by_key(|key|*key>>1); // same undirected pair only; country first
    let mut pixels=vec![0u8;MAP_PIXELS].into_boxed_slice();
    for key in keys{draw_dense_segment(&mut pixels,key);}
    Ok((pixels,visible_edges))
}
fn pixel(data: &mut [u8], x: i32, y: i32, c: [u8; 4]) {
    if x >= 0 && y >= 0 && x < W as i32 && y < H as i32 {
        let i = ((y as u32 * W + x as u32) * 4) as usize;
        data[i..i + 4].copy_from_slice(&c)
    }
}
fn disk(data: &mut [u8], p: DVec2, r: i32, c: [u8; 4]) {
    let (x, y) = (p.x.round() as i32, p.y.round() as i32);
    for dy in -r..=r {
        for dx in -r..=r {
            if dx * dx + dy * dy <= r * r {
                pixel(data, x + dx, y + dy, c)
            }
        }
    }
}
fn line(data: &mut [u8], a: DVec2, b: DVec2, c: [u8; 4], width: i32) {
    let steps = (a.distance(b).ceil() as usize).max(1).min(2 * W as usize);
    for i in 0..=steps {
        disk(data, a.lerp(b, i as f64 / steps as f64), width, c)
    }
}
fn ring(data: &mut [u8], p: DVec2, r: i32, c: [u8; 4]) {
    let (x, y) = (p.x.round() as i32, p.y.round() as i32);
    for dy in -r..=r {
        for dx in -r..=r {
            let d = dx * dx + dy * dy;
            if d <= r * r && d >= (r - 2) * (r - 2) {
                pixel(data, x + dx, y + dy, c)
            }
        }
    }
}
/// Actual canonical map frame/probes only. Discs are neutral navigation chart
/// backgrounds, not frost coverage. Positive thaw samples are individual
/// points; no interpolated heatmap/false clear coarse cells.
pub fn rasterize(
    adapter: &GlobalMapAdapter,
    frame: &GlobalMapFrame,
    probes: &[MapFrostProbe],
) -> Result<MapRaster, String> {
    let mut dense=None;
    rasterize_with_dense_cache(adapter,frame,probes,&mut dense)
}
fn rasterize_with_dense_cache(
    adapter:&GlobalMapAdapter,frame:&GlobalMapFrame,probes:&[MapFrostProbe],
    dense:&mut Option<DenseRoadLayer>,
)->Result<MapRaster,String>{
    if frame.story.world != adapter.world()
        || frame.homebase.direction!=adapter.homebase_direction()||frame.homebase.village!=adapter.homebase_village()
        || frame.villages.len() != adapter.villages().len()
        || adapter.roads().len() > MAX_DENSE_SOURCE_ROADS
        || probes.len() > crate::global_map_adapter::MAX_MAP_PROBES
    {
        return Err("map frame or geometry outside verified render budget".into());
    }
    let p = MapPlayerPose::new(frame.player.direction, frame.player.heading)?;
    if adapter.roads().len()>LEGACY_DRAW_ROADS{
        let key=DenseRoadKey::new(adapter,p);
        if dense.as_ref().is_none_or(|layer|layer.key!=key){*dense=Some(DenseRoadLayer::build(adapter,p)?);}
    }else{*dense=None;}
    let hemis = Hemisphere::pair(p);
    let mut data = vec![0; W as usize * H as usize * 4];
    for px in data.chunks_exact_mut(4) {
        px.copy_from_slice(&PAPER);
    }
    let mut stats = MapRasterStats::default();
    if let Some(layer)=dense.as_ref(){stats.road_segments=layer.visible_edges;}
    let mut markers = Vec::new();
    let mut standalone_homebase_pixels=Vec::with_capacity(2);
    for h in hemis {
        disk(&mut data, h.center, R as i32, SEA);
        ring(&mut data, h.center, R as i32 + 1, INK);
        for probe in probes {
            if probe.point.frost < 255 && h.visible(probe.direction) {
                disk(
                    &mut data,
                    h.project(probe.direction),
                    1,
                    if probe.point.frost == 0 { MINT } else { GOLD },
                );
                stats.thaw_probes += 1;
            }
        }
        if let Some(layer)=dense.as_ref(){
            layer.paint_hemisphere(&mut data,h);
        }else{
            // The <=16,384 road historical branch remains pixel-identical,
            // including projection bisection, line sampling and draw order.
            for r in adapter.roads() {
                if let Some((a, b)) = h.segment(r.start, r.end) {
                    let c = match r.kind {
                        RoadKind::CountryLane => RUST,
                        RoadKind::Footpath => MUTED,
                    };
                    line(
                        &mut data,
                        a,
                        b,
                        c,
                        if r.kind == RoadKind::CountryLane {1} else {0},
                    );
                    stats.road_segments += 1;
                }
            }
        }
        for (v, anchor) in frame.villages.iter().zip(adapter.villages()) {
            if v.anchor != *anchor || v.presentation.progress.id != anchor.id.0 {
                return Err("map village identity mismatch".into());
            }
            if !h.visible(anchor.direction) {
                continue;
            }
            let center = h.project(anchor.direction);
            let restored = v.presentation.restored;
            // A restored village may still have the final 2% of snow. Fill
            // is the discrete milestone; the ring is independent exact area.
            let has_remaining=v.remaining!=AreaUnits::ZERO;
            let nearest = frame
                .nearest_remaining_village
                .is_some_and(|n| n.target == anchor.id);
            let base = frame.homebase.village==Some(anchor.id);
            if nearest {
                ring(&mut data, center, 11, GOLD);
            }
            disk(&mut data, center, 7, if restored { MINT } else { PAPER });
            ring(&mut data, center, 7, if has_remaining { RUST } else { INK });
            // Homebase is square-in-circle: shape distinguishes from ordinary
            // villages even without color; existing nav-homebase icon labels navigation.
            if base {
                for x in -2..=2 {
                    for y in -2..=2 {
                        pixel(
                            &mut data,
                            center.x.round() as i32 + x,
                            center.y.round() as i32 + y,
                            INK,
                        );
                    }
                }
            }
            markers.push(MapUiMarker {
                id: anchor.id,
                pixel: center.as_vec2(),
                restored,
                has_remaining,
                homebase: base,
                nearest,
            });
            stats.marker_count += 1;
            if restored {
                stats.restored_markers += 1;
            }
        }
        // The selected standalone original base is a navigation square only.
        // Its exact projected origin is not a fake story village/mint disc.
        if frame.homebase.village.is_none()&&h.visible(frame.homebase.direction){
            let center=h.project(frame.homebase.direction);
            for x in -5i32..=5 {for y in -5i32..=5 {
                let c=if x.abs()==5||y.abs()==5||(x.abs()<=2&&y.abs()<=2){INK}else{PAPER};
                pixel(&mut data,center.x.round() as i32+x,center.y.round() as i32+y,c);
            }}
            standalone_homebase_pixels.push(center.as_vec2());
        }
    }
    // Current player at front-centre; map up is their actual heading, not
    // north or camera render origin. Arrow stays legible over home/roads.
    let center = hemis[0].center;
    disk(&mut data, center, 5, INK);
    line(
        &mut data,
        center + DVec2::new(0., -13.),
        center + DVec2::new(-6., -5.),
        INK,
        1,
    );
    line(
        &mut data,
        center + DVec2::new(0., -13.),
        center + DVec2::new(6., -5.),
        INK,
        1,
    );
    line(&mut data, center, center + DVec2::new(0., -12.), INK, 1);
    Ok(MapRaster {
        projection:MapRasterProjection{world:frame.story.world,source:frame.source_sequence,pose:p},
        pixels: data,
        markers,
        standalone_homebase_pixels,
        stats,
    })
}
/// Reproject one stored body-unit annotation onto the current actual
/// raster, using only a small bounded diamond. No extra image/texture,
/// village marker, work dispatch, or full-surface traversal.
fn draw_local_ping(raster:&mut MapRaster,ping:LocalMapPing){
    if ping.world!=raster.projection.world||!ping.direction.is_finite(){return;}
    for h in Hemisphere::pair(raster.projection.pose){
        if !h.visible(ping.direction){continue;}
        let pos=h.project(ping.direction);
        let x=pos.x.round()as i32;let y=pos.y.round()as i32;
        // A contrasting diamond distinct from round villages and square
        // Homebase. Clip the few pixels to the actual hemisphere silhouette.
        for dy in -8i32..=8{for dx in -8i32..=8{
            let d=dx.abs()+dy.abs();
            if !matches!(d,0..=8){continue;}
            let point=DVec2::new(f64::from(x+dx),f64::from(y+dy));
            if point.distance_squared(h.center)>R*R{continue;}
            let c=if d>=6||d<=1{INK}else{GOLD};
            pixel(&mut raster.pixels,x+dx,y+dy,c);
        }}
    }
}
/// One pennant on the same projection as the local diamond. Face inward
/// at the rim and leave the centre of a coincident diamond unobscured.
fn draw_partner_ping(raster: &mut MapRaster, ping: LocalMapPing) {
    if ping.world != raster.projection.world || !ping.direction.is_normalized() {
        return;
    }
    for h in Hemisphere::pair(raster.projection.pose) {
        if !h.visible(ping.direction) {
            continue;
        }
        let p = h.project(ping.direction).round();
        let sx = if p.x > h.center.x { -1 } else { 1 };
        let sy = if p.y > h.center.y { -1 } else { 1 };
        let mut stamp = |dx: i32, dy: i32, color| {
            let x = p.x as i32 + sx * dx;
            let y = p.y as i32 + sy * dy;
            if DVec2::new(f64::from(x), f64::from(y)).distance_squared(h.center) <= R * R {
                pixel(&mut raster.pixels, x, y, color);
            }
        };
        // A short leader touches the exact target. Shift the pole inwards
        // to keep its outline legible where a disc meets the map gutter.
        for dy in 0..=24 {
            for dx in -2i32..=2 {
                stamp(dy.min(5) + dx, dy, if dx.abs() == 2 { PAPER } else { INK });
            }
        }
        for dx in 0i32..=14 {
            let half = (14 - dx) / 2;
            for dy in -half..=half {
                let edge = dy.abs() + 1 >= half || dx == 0;
                stamp(7 + dx, 17 + dy, if edge { INK } else { GOLD });
            }
        }
    }
}
fn exact_area(a: AreaUnits, lang: MapUiLanguage) -> String {
    let whole = a.0 / 1_000_000;
    let rem = a.0 % 1_000_000;
    if rem == 0 {
        return whole.to_string();
    }
    let frac = format!("{rem:06}");
    format!(
        "{whole}{}{}",
        if lang == MapUiLanguage::German {
            ','
        } else {
            '.'
        },
        frac.trim_end_matches('0')
    )
}
fn bearing_label(b: MapBearing, lang:MapUiLanguage)->String {
    direction_label(b.distance_m,b.relative_rad,lang)
}
fn direction_label(distance_m:f64,relative_rad:Option<f64>,lang: MapUiLanguage) -> String {
    let distance = if distance_m >= 1000. {
        format!("{:.1} km", distance_m / 1000.)
    } else {
        format!("{:.0} m", distance_m)
    };
    let direction = match relative_rad {
        Some(r) if r.abs() < 0.20 => {
            if lang == MapUiLanguage::German {
                "geradeaus"
            } else {
                "ahead"
            }
        }
        Some(r) if r.abs() > 2.94 => {
            if lang == MapUiLanguage::German {
                "hinter dir"
            } else {
                "behind"
            }
        }
        Some(r) => {
            if r > 0. {
                if lang == MapUiLanguage::German {
                    "rechts"
                } else {
                    "right"
                }
            } else {
                if lang == MapUiLanguage::German {
                    "links"
                } else {
                    "left"
                }
            }
        }
        None => {
            if distance_m < 0.01 {
                if lang == MapUiLanguage::German {
                    "hier"
                } else {
                    "here"
                }
            } else {
                "—"
            }
        }
    };
    format!("{distance} · {direction}")
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MapUiLabels {
    pub header: String,
    pub metrics: String,
    pub front: String,
    pub back: String,
    pub legend: String,
    pub home: String,
    pub nearest: String,
    pub footer: String,
}
pub fn labels(frame: &GlobalMapFrame, lang: MapUiLanguage) -> MapUiLabels {
    let german = lang == MapUiLanguage::German;
    let thaw = exact_area(frame.story.planet_thawed, lang);
    let remaining = exact_area(frame.remaining, lang);
    let nearest = frame.nearest_remaining_village.and_then(|b| {
        frame
            .villages
            .iter()
            .find(|v| v.anchor.id == b.target)
            .map(|v| (b, v.remaining))
    });
    let nearest=if let Some((b,left))=nearest{
        format!("{} {} · {} · {} m² {}",if german{"Dorfrest"}else{"Village remaining"},b.target.0,bearing_label(b,lang),exact_area(left,lang),if german{"Rest"}else{"remaining"})
    }else if frame.story.planet_restored&&frame.remaining==AreaUnits::ZERO{
        // This is the existing confirmed planet-completion flag, never a
        // victory inferred from all restored village milestones or rounding.
        if german{"Planet vollständig eisfrei"}else{"Planet completely thawed"}.into()
    }else if frame.remaining!=AreaUnits::ZERO&&frame.villages.iter().all(|v|v.remaining==AreaUnits::ZERO){
        if german{format!("Dorfregionen eisfrei · {remaining} m² außerhalb")}else{format!("Village regions clear · {remaining} m² outside")}
    }else{
        if german{"Kein Dorfrestziel bestätigt"}else{"No village remaining target confirmed"}.into()
    };
    MapUiLabels{
        header:if german{"WALDPLANET / KARTE"}else{"FOREST PLANET / MAP"}.into(),
        metrics:if german{format!("{thaw} m² aufgetaut · {remaining} m² Rest · {}/{} Dörfer wiederhergestellt",frame.story.villages_restored,frame.story.villages_total)}else{format!("{thaw} m² thawed · {remaining} m² remaining · {}/{} villages restored",frame.story.villages_restored,frame.story.villages_total)},
        front:if german{"VORNE · BLICKRICHTUNG"}else{"FRONT · HEADING"}.into(),back:if german{"GEGENSEITE"}else{"OPPOSITE SIDE"}.into(),
        legend:if german{"Mint: wiederhergestellt · Rostring: Restfläche · Quadrat: Basis · Goldring: nächster Rest"}else{"Mint: restored · Rust ring: remaining · Square: homebase · Gold ring: next remaining"}.into(),
        home:format!("{} · {}",if german{"Heimatbasis"}else{"Homebase"},direction_label(frame.homebase.distance_m,frame.homebase.relative_rad,lang)),nearest,
        footer:if german{"Frostpunkte sind Stichproben, keine Flächenabdeckung."}else{"Frost dots are individual samples, not area coverage."}.into(),
    }
}
/// Real required asset load gate. Handles alone are not loaded assets. The
/// overlay is hidden until all three existing icons and both fonts are ready.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MapUiAssetState {
    Pending,
    Ready,
    Failed,
}
/// Native ECS owner. No key binding of its own; central input calls set_open
/// and suppresses movement/shop/fleet actions while this overlay is active.
#[derive(Resource)]
pub struct GlobalMapUi {
    root: Entity,
    panel: Entity,
    map: Entity,
    image: Handle<Image>,
    required_icons: [Handle<Image>; 3],
    required_fonts: [Handle<Font>; 2],
    texts: [Entity; 8],
    open: bool,
    elapsed: f32,
    layout: Option<MapOverlayLayout>,
    language: MapUiLanguage,
    close_hint: Option<String>,
    last_raster: Option<MapRaster>,
    // Dense roads are presentation-only. World/pose + the same live
    // immutable adapter allocation gate reuse between 0.25s refreshes.
    dense_roads:Option<DenseRoadLayer>,
    // At most one local annotation, valid only for this open map lifetime.
    local_ping:Option<LocalMapPing>,
    // The session supplies the current confirmed target even while closed.
    partner_ping: Option<LocalMapPing>,
}

/// Repeated snapshots must not bypass the ordinary map refresh cadence.
/// A clear affects only the partner annotation, never the local pointer.
pub(crate) fn partner_ping(world: &mut World, ping: Option<LocalMapPing>) {
    if let Some(mut ui) = world.get_resource_mut::<GlobalMapUi>() {
        if ui.partner_ping != ping {
            ui.partner_ping = ping;
            ui.elapsed = UPDATE_S;
        }
    }
}
fn rect(x: f32, y: f32, w: f32, h: f32) -> Node {
    Node {
        position_type: PositionType::Absolute,
        left: px(x),
        top: px(y),
        width: px(w),
        height: px(h),
        ..default()
    }
}
impl GlobalMapUi {
    pub fn spawn(world: &mut World) -> Result<Self, String> {
        let assets = world
            .get_resource::<AssetServer>()
            .ok_or("map asset server missing")?;
        let bold: Handle<Font> = assets.load("fonts/FiraSans-Bold.ttf");
        let regular: Handle<Font> = assets.load("fonts/FiraSans-Regular.ttf");
        let icons: [Handle<Image>; 3] = [MAP_ICON_ID, HOMEBASE_ICON_ID, FROST_ICON_ID]
            .map(|id| assets.load(format!("studio/cozy/icons/status/raster/{id}-48.png")));
        let texture = Image::new(
            Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            vec![0; W as usize * H as usize * 4],
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        );
        let image = world
            .get_resource_mut::<Assets<Image>>()
            .ok_or("map image assets missing")?
            .add(texture);
        let root = world
            .spawn((
                Name::new("Global confirmed map overlay"),
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100.),
                    height: percent(100.),
                    display: Display::None,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    ..default()
                },
                BackgroundColor(Color::srgba(0.10, 0.24, 0.23, 0.48)),
                GlobalZIndex(110),
                Pickable::IGNORE,
            ))
            .id();
        let panel = world
            .spawn((
                ChildOf(root),
                Node {
                    border_radius: BorderRadius::all(px(14.)),
                    border: UiRect::all(px(2.)),
                    ..default()
                },
                BackgroundColor(color(PAPER)),
                BorderColor::all(color(INK)),
                Pickable::IGNORE,
            ))
            .id();
        let map = world
            .spawn((
                ChildOf(panel),
                rect(0., 0., 0., 0.),
                ImageNode::new(image.clone()),
                Pickable::IGNORE,
            ))
            .id();
        let sizes = [24., 17., 13., 13., 14., 16., 16., 13.];
        let texts = std::array::from_fn(|i| {
            world
                .spawn((
                    ChildOf(panel),
                    Text::new(""),
                    TextFont::from_font_size(sizes[i]).with_font(if matches!(i, 0 | 1 | 5 | 6) {
                        bold.clone()
                    } else {
                        regular.clone()
                    }),
                    TextColor(color(if i == 7 { MUTED } else { INK })),
                    TextLayout::no_wrap(),
                    Node {
                        overflow: Overflow::clip(),
                        ..rect(0., 0., 0., 0.)
                    },
                    Pickable::IGNORE,
                ))
                .id()
        });
        // These semantic source PNGs are the existing approved status icons.
        for (i, handle) in icons.iter().cloned().enumerate() {
            world.spawn((
                ChildOf(panel),
                Name::new(match i {
                    0 => "Map icon",
                    1 => "Homebase icon",
                    _ => "Frost sample icon",
                }),
                MapUiIcon(i),
                rect(0., 0., 24., 24.),
                ImageNode::new(handle),
                Pickable::IGNORE,
            ));
        }
        Ok(Self {
            root,
            panel,
            map,
            image,
            required_icons: icons,
            required_fonts: [bold, regular],
            texts,
            open: false,
            elapsed: UPDATE_S,
            layout: None,
            language: MapUiLanguage::German,
            close_hint: None,
            last_raster: None,
            dense_roads:None,
            local_ping:None,
            partner_ping: None,
        })
    }
    /// Read actual Bevy AssetServer state and resident asset data. No fallback
    /// icons/font or alternate bank may silently appear in the map.
    pub fn asset_state(&self, world: &World) -> MapUiAssetState {
        let (Some(server), Some(images), Some(fonts)) = (
            world.get_resource::<AssetServer>(),
            world.get_resource::<Assets<Image>>(),
            world.get_resource::<Assets<Font>>(),
        ) else {
            return MapUiAssetState::Failed;
        };
        let mut pending = false;
        for h in &self.required_icons {
            match server.get_load_state(h.id()) {
                Some(LoadState::Failed(_)) => return MapUiAssetState::Failed,
                Some(LoadState::Loaded) if server.is_loaded_with_dependencies(h.id()) => {
                    if images
                        .get(h)
                        .is_none_or(|image| image.size() != UVec2::splat(48))
                    {
                        return MapUiAssetState::Failed;
                    }
                }
                _ => pending = true,
            }
        }
        for h in &self.required_fonts {
            match server.get_load_state(h.id()) {
                Some(LoadState::Failed(_)) => return MapUiAssetState::Failed,
                Some(LoadState::Loaded) if server.is_loaded_with_dependencies(h.id()) => {
                    if fonts.get(h).is_none_or(|font| {
                        let data: &[u8] = font.data.as_ref();
                        !data.starts_with(&[0, 1, 0, 0])
                    }) {
                        return MapUiAssetState::Failed;
                    }
                }
                _ => pending = true,
            }
        }
        if pending {
            MapUiAssetState::Pending
        } else {
            MapUiAssetState::Ready
        }
    }
    pub fn is_open(&self) -> bool {
        self.open
    }
    pub fn set_open(&mut self, world: &mut World, open: bool) {
        if self.open != open {
            self.open = open;
            self.elapsed = UPDATE_S;
            self.last_raster = None;
            self.dense_roads=None;
            self.local_ping=None;
            // Never reopen displaying a stale frame from the previous world.
            if let Some(mut n) = world.get_mut::<Node>(self.root) {
                n.display = Display::None;
            }
        }
    }
    pub fn set_language(&mut self, language: MapUiLanguage) {
        if self.language != language {
            self.language = language;
            self.elapsed = UPDATE_S;
        }
    }
    /// Central input owner supplies its actual keyboard/controller binding.
    pub fn set_close_hint(&mut self, hint: Option<String>) {
        if self.close_hint != hint {
            self.close_hint = hint;
            self.elapsed = UPDATE_S;
        }
    }
    pub fn marker_at(&self, map_uv: Vec2) -> Option<VillageId> {
        if !self.open {
            return None;
        }
        self.last_raster.as_ref()?.marker_at(map_uv)
    }
    pub fn layout(&self) -> Option<MapOverlayLayout> {
        self.layout
    }
    /// The native input owner uses this actual image entity's current
    /// computed transform/size to convert a pointer into map-local UV.
    pub(crate) fn map_image_entity(&self)->Entity{self.map}
    /// Accept one local pointer intent only against the actual last displayed
    /// projection and matching current confirmed frame / viewport. No nearest
    /// village fallback; off-disc/gutter and stale/foreign reads fail closed.
    pub(crate) fn set_local_ping_from_raster(&mut self,uv:Vec2,current:&GlobalMapFrame,viewport:Vec2)
        ->Result<LocalMapPing,String>{
        if !self.open||self.layout!=Some(MapOverlayLayout::for_viewport(viewport)?){
            return Err("local map ping requires current displayed map layout".into());
        }
        let raster=self.last_raster.as_ref().ok_or("no current confirmed displayed map")?;
        if !raster.projection.matches(current){return Err("local map ping has stale/foreign displayed projection".into());}
        let direction=raster.projection.direction_at(uv).ok_or("local map ping is outside both globe discs")?;
        let ping=LocalMapPing{world:raster.projection.world,direction};
        self.local_ping=Some(ping);
        self.elapsed=UPDATE_S;
        Ok(ping)
    }
    pub(crate) fn clear_local_ping(&mut self)->bool{
        let existed=self.local_ping.take().is_some();
        if existed{self.elapsed=UPDATE_S;}
        existed
    }
    pub(crate) fn local_ping(&self)->Option<LocalMapPing>{self.open.then_some(self.local_ping).flatten()}
    pub fn refresh(
        &mut self,
        world: &mut World,
        adapter: &GlobalMapAdapter,
        surface: &FrostSurface,
        frame: &GlobalMapFrame,
        viewport: Vec2,
        dt_s: f32,
    ) -> Result<bool, String> {
        if !self.open {
            return Ok(false);
        }
        let result = self.refresh_open(world, adapter, surface, frame, viewport, dt_s);
        if result.is_err() {
            self.set_open(world, false);
        }
        result
    }
    fn refresh_open(
        &mut self,
        world: &mut World,
        adapter: &GlobalMapAdapter,
        surface: &FrostSurface,
        frame: &GlobalMapFrame,
        viewport: Vec2,
        dt_s: f32,
    ) -> Result<bool, String> {
        if frame.story.world!=adapter.world()||frame.homebase.direction!=adapter.homebase_direction()
            ||frame.homebase.village!=adapter.homebase_village(){
            // Fail before raster cadence could retain the old selected marker.
            return Err("foreign confirmed map frame".into());
        }
        match self.asset_state(world) {
            MapUiAssetState::Ready => {}
            MapUiAssetState::Failed => {
                return Err("required map icon or Fira font failed to load".into());
            }
            MapUiAssetState::Pending => {
                self.elapsed = UPDATE_S;
                self.last_raster = None;
                self.dense_roads=None;
                if let Some(mut n) = world.get_mut::<Node>(self.root) {
                    n.display = Display::None;
                }
                return Ok(false);
            }
        }
        if self.local_ping.is_some_and(|p|p.world!=frame.story.world){self.clear_local_ping();}
        if self.partner_ping.is_some_and(|p| p.world != frame.story.world) {
            self.partner_ping = None;
            self.elapsed = UPDATE_S;
        }
        // Invalidate before the cadence guard, so an actual replacement or
        // re-oriented display cannot retain a dense projection from another
        // adapter/pose. Confirmed progress alone does not invalidate roads.
        let pose=MapPlayerPose::new(frame.player.direction,frame.player.heading)?;
        if self.dense_roads.as_ref().is_some_and(|layer|layer.key!=DenseRoadKey::new(adapter,pose)){
            self.dense_roads=None;self.last_raster=None;self.elapsed=UPDATE_S;
        }
        let l = MapOverlayLayout::for_viewport(viewport)?;
        if self.layout != Some(l) {
            self.apply_layout(world, l);
            self.layout = Some(l);
            self.elapsed = UPDATE_S;
        }
        if dt_s.is_finite() && dt_s >= 0. {
            self.elapsed = (self.elapsed + dt_s).min(UPDATE_S);
        }
        if self.elapsed < UPDATE_S {
            return Ok(false);
        }
        self.elapsed = 0.;
        let probes = adapter.frost_probes(surface)?;
        let mut raster = rasterize_with_dense_cache(adapter,frame,&probes,&mut self.dense_roads)?;
        if let Some(ping) = self.partner_ping {
            draw_partner_ping(&mut raster, ping);
        }
        if let Some(ping)=self.local_ping{draw_local_ping(&mut raster,ping);}
        {
            let mut images = world
                .get_resource_mut::<Assets<Image>>()
                .ok_or("map texture resources missing")?;
            let mut tex = images.get_mut(&self.image).ok_or("map image missing")?;
            tex.data = Some(std::mem::take(&mut raster.pixels));
        }
        let mut label = labels(frame, self.language);
        // The full German footer with both marks and the controls takes
        // about 943px in Fira Sans 13. Keep controls visible on narrow panels.
        let compact = self.partner_ping.is_some() && l.panel.x < 1024.;
        let german = self.language == MapUiLanguage::German;
        if compact {
            label.footer = if german { "Proben" } else { "Samples" }.into();
        }
        if self.partner_ping.is_some() {
            label.footer.push_str(match (german, compact) {
                (true, true) => " · Wimpel: Koop-Ping",
                (false, true) => " · Flag: co-op ping",
                (true, false) => " · Wimpel: Partner-Ping",
                (false, false) => " · Flag: partner ping",
            });
        }
        if self.local_ping.is_some() {
            label.footer.push_str(match (german, compact) {
                (true, true) => " · Raute: du",
                (false, true) => " · Diamond: you",
                (true, false) => "   |   Raute: eigene Markierung",
                (false, false) => "   |   Diamond: local marker",
            });
        }
        if let Some(hint) = &self.close_hint {
            label.footer.push_str("   ·   ");
            label.footer.push_str(hint);
        }
        for (e, s) in self.texts.into_iter().zip([
            label.header,
            label.metrics,
            label.front,
            label.back,
            label.legend,
            label.home,
            label.nearest,
            label.footer,
        ]) {
            if let Some(mut t) = world.get_mut::<Text>(e) {
                **t = s;
            }
        }
        self.last_raster = Some(raster);
        if let Some(mut node) = world.get_mut::<Node>(self.root) {
            node.display = Display::Flex;
        }
        Ok(true)
    }
    fn apply_layout(&self, world: &mut World, l: MapOverlayLayout) {
        if let Some(mut n) = world.get_mut::<Node>(self.panel) {
            n.width = px(l.panel.x);
            n.height = px(l.panel.y);
        }
        if let Some(mut n) = world.get_mut::<Node>(self.map) {
            *n = rect(l.map_origin.x, l.map_origin.y, l.map_size.x, l.map_size.y);
        }
        let end = l.map_origin.y + l.map_size.y;
        let w = l.panel.x;
        let mid = l.map_origin.x + l.map_size.x * 0.5;
        let rows = [
            [47., 14., w - 65., 36.],
            [18., 54., w - 36., 30.],
            [l.map_origin.x + 8., 81., l.map_size.x * 0.5 - 16., 20.],
            [mid + 8., 81., l.map_size.x * 0.5 - 16., 20.],
            [18., end + 8., w - 36., 22.],
            [47., end + 33., w - 65., 26.],
            [18., end + 59., w - 36., 26.],
            [47., end + 89., w - 65., 20.],
        ];
        for (e, [x, y, w, h]) in self.texts.into_iter().zip(rows) {
            if let Some(mut n) = world.get_mut::<Node>(e) {
                *n = Node {
                    overflow: Overflow::clip(),
                    ..rect(x, y, w, h)
                };
            }
        }
        let mut query = world.query::<(&MapUiIcon, &ChildOf, &mut Node)>();
        for (i, p, mut n) in query.iter_mut(world) {
            if p.parent() == self.panel {
                let y = match i.0 {
                    0 => 16.,
                    1 => end + 32.,
                    _ => end + 85.,
                };
                *n = rect(18., y, 24., 24.);
            }
        }
    }
    pub fn despawn(self, world: &mut World) {
        let _ = world.despawn(self.root);
        if let Some(mut images) = world.get_resource_mut::<Assets<Image>>() {
            images.remove(self.image.id());
        }
    }
}
#[derive(Component)]
struct MapUiIcon(usize);

#[cfg(test)]
mod map_ui_tests {
    use super::*;
    use crate::{
        global_story_adapter::{GlobalStoryAdapter, GlobalStoryView},
        layout::{ForestLayout, ForestLayoutSettings},
        preview_story::StorySettings,
        progression::{VillageMilestone, VillageStatus},
        terrain::ForestTerrain,
    };
    use bevy::{
        asset::{AssetApp, AssetPlugin},
        image::{CompressedImageFormats, ImageLoader},
        text::{FontLoader, FontSource},
    };
    use std::{
        path::PathBuf,
        time::{Duration, Instant},
    };
    fn wait_assets(app: &mut App, ui: &GlobalMapUi, expected: MapUiAssetState) {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            app.update();
            let state = ui.asset_state(app.world());
            if state == expected {
                return;
            }
            assert_ne!(
                state,
                MapUiAssetState::Failed,
                "required real map asset failed"
            );
            assert!(
                Instant::now() < deadline,
                "timed out waiting for real map assets: {state:?}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn pixel_fingerprint(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf29ce484222325u64, |h, &b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        })
    }
    fn check_loaded_assets(w: &mut World, ui: &GlobalMapUi, root: &std::path::Path) -> Vec<Entity> {
        let mut icon_entities = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        let mut q = w.query::<(Entity, &MapUiIcon, &Name, &ImageNode, &ChildOf, &Node)>();
        let layout = ui.layout().unwrap();
        let end = layout.map_origin.y + layout.map_size.y;
        for (e, i, name, node, parent, pos) in q.iter(w) {
            assert_eq!(parent.parent(), ui.panel);
            assert!(seen.insert(node.image.id()));
            let id = [MAP_ICON_ID, HOMEBASE_ICON_ID, FROST_ICON_ID][i.0];
            let names = ["Map icon", "Homebase icon", "Frost sample icon"];
            assert_eq!(name.as_str(), names[i.0]);
            assert_eq!(node.image.id(), ui.required_icons[i.0].id());
            assert_eq!(pos.left, px(18.));
            assert_eq!(pos.top, px([16., end + 32., end + 85.][i.0]));
            assert_eq!(pos.width, px(24.));
            assert_eq!(pos.height, px(24.));
            let rel = format!("studio/cozy/icons/status/raster/{id}-48.png");
            assert_eq!(
                node.image.path().unwrap().path(),
                std::path::Path::new(&rel)
            );
            assert!(
                w.resource::<AssetServer>()
                    .is_loaded_with_dependencies(node.image.id())
            );
            let image = w
                .resource::<Assets<Image>>()
                .get(&node.image)
                .expect("actual decoded PNG exists");
            assert_eq!(image.size(), UVec2::splat(48));
            assert_eq!(
                image.texture_descriptor.format,
                TextureFormat::Rgba8UnormSrgb
            );
            let pixels = image.data.as_ref().unwrap();
            assert_eq!(pixels.len(), 48 * 48 * 4);
            // Fixed independent standard-library PNG decode of verified stage bytes.
            assert_eq!(
                pixel_fingerprint(pixels),
                [0xa9c92b99c37e170d, 0xb23c142f91497636, 0xb99bb73e5e423bdf][i.0]
            );
            assert_eq!(
                pixels.chunks_exact(4).filter(|p| p[3] > 0).count(),
                [1182, 1093, 1097][i.0]
            );
            assert!(pixels.chunks_exact(4).any(|p| p[3] == 0));
            icon_entities.push(e);
        }
        assert_eq!(icon_entities.len(), 3);
        assert_eq!(seen.len(), 3);
        assert_ne!(ui.required_fonts[0].id(), ui.required_fonts[1].id());
        for (i, h) in ui.required_fonts.iter().enumerate() {
            let rel = ["fonts/FiraSans-Bold.ttf", "fonts/FiraSans-Regular.ttf"][i];
            assert_eq!(h.path().unwrap().path(), std::path::Path::new(rel));
            assert!(
                w.resource::<AssetServer>()
                    .is_loaded_with_dependencies(h.id())
            );
            let f = w
                .resource::<Assets<Font>>()
                .get(h)
                .expect("actual loaded Fira font");
            let data: &[u8] = f.data.as_ref();
            assert_eq!(data, std::fs::read(root.join(rel)).unwrap());
            assert_eq!(data.len(), [473876, 440984][i]);
            assert_eq!(
                pixel_fingerprint(data),
                [0xfdd43a0e2c38aa1b, 0x203e704df4160d7e][i]
            );
        }
        for (i, e) in ui.texts.iter().enumerate() {
            let f = w.get::<TextFont>(*e).unwrap();
            let FontSource::Handle(h) = &f.font else {
                panic!("map font replaced by fallback")
            };
            assert_eq!(
                h.id(),
                ui.required_fonts[if matches!(i, 0 | 1 | 5 | 6) { 0 } else { 1 }].id()
            );
            assert_eq!(w.get::<ChildOf>(*e).unwrap().parent(), ui.panel);
        }
        assert_eq!(w.get::<ChildOf>(ui.panel).unwrap().parent(), ui.root);
        assert_eq!(w.get::<ChildOf>(ui.map).unwrap().parent(), ui.panel);
        assert_eq!(w.get::<Children>(ui.panel).unwrap().len(), 12);
        icon_entities
    }
    #[test]
    fn local_ping_projection_roundtrip_front_back_gutter_and_stale_pose(){
        let pose=MapPlayerPose::new(DVec3::Z,DVec3::Y).unwrap();
        let projection=MapRasterProjection{world:ProgressWorldId{seed:42,layout_version:1,layout_fingerprint:5},source:7,pose};
        let [front,back]=Hemisphere::pair(pose);
        let uv=|p:DVec2|(p/DVec2::new(f64::from(W),f64::from(H))).as_vec2();
        for (h,p) in [(front,DVec3::Z),(back,-DVec3::Z),
            (front,DVec3::new(0.35,0.2,0.9).normalize()),
            (back,DVec3::new(-0.3,0.5,-0.8).normalize())]{
            let actual=projection.direction_at(uv(h.project(p))).unwrap();
            assert!(actual.is_normalized()&&actual.distance(p)<1e-6);
        }
        assert!(projection.direction_at(Vec2::splat(0.5)).is_none());
        assert!(projection.direction_at(Vec2::new(0.01,0.01)).is_none());
        assert!(projection.direction_at(Vec2::new(-0.1,0.5)).is_none());
        assert!(projection.direction_at(Vec2::new(f32::NAN,0.5)).is_none());
        // Near horizon points retain hemisphere side, not a snapped village
        // or a point behind the globe.
        let edge=DVec3::new(0.999,0.,0.0447).normalize();
        assert!(projection.direction_at(uv(front.project(edge))).unwrap().distance(edge)<1e-5);
        let rotated=MapRasterProjection{pose:MapPlayerPose::new(DVec3::Z,DVec3::X).unwrap(),..projection};
        let old_uv=uv(front.project(DVec3::new(0.4,0.,0.916515138991168).normalize()));
        assert!(rotated.direction_at(old_uv).unwrap().distance(projection.direction_at(old_uv).unwrap())>0.4);
    }
    #[test]
    fn partner_ping_both_discs_and_rim_keep_local_diamond_and_no_click_target() {
        let pose = MapPlayerPose::new(DVec3::Z, DVec3::Y).unwrap();
        let world = ProgressWorldId {
            seed: 42,
            layout_version: 1,
            layout_fingerprint: 5,
        };
        let mut raster = MapRaster {
            projection: MapRasterProjection {
                world,
                source: 7,
                pose,
            },
            pixels: vec![0; MAP_PIXELS * 4],
            markers: Vec::new(),
            standalone_homebase_pixels: Vec::new(),
            stats: MapRasterStats::default(),
        };
        let foreign = ProgressWorldId { seed: 43, ..world };
        draw_partner_ping(
            &mut raster,
            LocalMapPing {
                world: foreign,
                direction: DVec3::Z,
            },
        );
        assert!(raster.pixels.iter().all(|&b| b == 0));
        for direction in [DVec3::Z, -DVec3::Z, DVec3::X, DVec3::Y] {
            raster.pixels.fill(0);
            let ping = LocalMapPing { world, direction };
            draw_partner_ping(&mut raster, ping);
            draw_local_ping(&mut raster, ping);
            for h in Hemisphere::pair(pose) {
                if !h.visible(direction) {
                    continue;
                }
                let p = h.project(direction);
                let sx = if p.x > h.center.x { -1 } else { 1 };
                let sy = if p.y > h.center.y { -1 } else { 1 };
                let at = |dx: i32, dy: i32| {
                    let x = (p.x as i32 + sx * dx) as usize;
                    let y = (p.y as i32 + sy * dy) as usize;
                    let i = (y * W as usize + x) * 4;
                    &raster.pixels[i..i + 4]
                };
                assert_eq!(at(2, 2), &GOLD, "local diamond");
                assert_eq!(at(10, 17), &GOLD, "partner pennant");
                assert!(
                    raster
                        .marker_at(p.as_vec2() / Vec2::new(W as f32, H as f32))
                        .is_none()
                );
            }
            assert_eq!(raster.stats, MapRasterStats::default());
        }
    }

    fn dense_test_road(id:u64,start:DVec3,end:DVec3,kind:RoadKind)->RoadSegment{
        RoadSegment{id:crate::layout::RoadId(id),from:crate::layout::NodeId(1),to:crate::layout::NodeId(2),
            start:start.normalize(),end:end.normalize(),kind,half_width_m:1.0,
            length_m:1.0,sampled_max_grade_deg:0.,sampled_max_surface_slope_deg:0.,sampled_min_elevation_m:0.}
    }
    #[test]
    fn dense_real_pairs_deduplicate_above_legacy_cap_and_country_precedes(){
        let pose=MapPlayerPose::new(DVec3::Z,DVec3::Y).unwrap();
        let a=DVec3::new(-0.2,0.,1.);let b=DVec3::new(-0.12,0.,1.);
        let foot=dense_test_road(1,a,b,RoadKind::Footpath);
        let country=dense_test_road(2,b,a,RoadKind::CountryLane);
        // Deliberate source-only projection stress: many already-validated
        // short pairs collapse to the same visible pixels. This is not a
        // synthetic graph replacing acceptance of a real Large layout.
        let mut many=vec![foot;LEGACY_DRAW_ROADS+1];many.push(country);
        let (mask,count)=project_dense_roads(&many,pose).unwrap();
        let (expected,only_count)=project_dense_roads(&[country],pose).unwrap();
        assert_eq!(count,many.len());assert_eq!(only_count,1);
        assert_eq!(mask,expected);assert!(mask.iter().any(|&v|v==2));assert!(mask.iter().all(|&v|v!=1));
        assert_eq!(mask.len(),MAP_PIXELS);
        let (reversed,count)=project_dense_roads(&[country,foot],pose).unwrap();
        assert_eq!(count,2);assert_eq!(reversed,expected);
    }
    #[test]
    fn dense_only_actual_clipped_segments_no_cross_gutter_or_shortcut(){
        let pose=MapPlayerPose::new(DVec3::Z,DVec3::Y).unwrap();
        let crossing=dense_test_road(1,DVec3::new(1.,0.02,0.10),DVec3::new(1.,0.02,-0.10),RoadKind::CountryLane);
        let left=dense_test_road(2,DVec3::new(-0.38,0.,1.),DVec3::new(-0.30,0.,1.),RoadKind::Footpath);
        let right=dense_test_road(3,DVec3::new(0.30,0.,1.),DVec3::new(0.38,0.,1.),RoadKind::Footpath);
        let (mask,count)=project_dense_roads(&[left,crossing,right],pose).unwrap();
        assert_eq!(count,4); // two real visible pieces of one horizon edge
        let hemis=Hemisphere::pair(pose);
        for h in hemis{
            let (a,b)=h.dense_segment(crossing.start,crossing.end).unwrap();
            let (old_a,old_b)=h.segment(crossing.start,crossing.end).unwrap();
            assert!(a.distance(old_a)<1e-6&&b.distance(old_b)<1e-5);
            let at=dense_pixel_index(b).unwrap();assert_eq!(mask[at],2);
        }
        let center=dense_pixel_index(hemis[0].center).unwrap();
        assert_eq!(mask[center],0); // no invented bridge from left to right
        assert!((0..H as usize).all(|y|mask[y*W as usize+W as usize/2]==0));
        let bad=dense_test_road(9,DVec3::X,-DVec3::X,RoadKind::CountryLane);
        assert!(project_dense_roads(&[bad],pose).is_err());
    }
    #[test]
    fn actual_confirmed_map_native_overlay_pixels_labels_safe_layout_and_guest() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = *layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let mut frost = FrostSurface::new(2000., 2048).unwrap();
        let settings = StorySettings {
            village_region_extra_m: 0.,
            village_milestones: vec![
                VillageMilestone {
                    id: 8,
                    threshold_ppm: 1,
                    status: VillageStatus::LightsOn,
                    reward: 3,
                },
                VillageMilestone {
                    id: 9,
                    threshold_ppm: 8,
                    status: VillageStatus::Habitable,
                    reward: 5,
                },
                VillageMilestone {
                    id: 10,
                    threshold_ppm: 980000,
                    status: VillageStatus::Restored,
                    reward: 7,
                },
            ],
            planet_completion_reward: 13,
        };
        let mut story = GlobalStoryAdapter::new(&layout, &frost, &settings).unwrap();
        let mut adapter = GlobalMapAdapter::new(&layout, &frost, &settings, 17).unwrap();
        let pose = MapPlayerPose::new(home.direction, home.access_heading).unwrap();
        let first = adapter.host_frame(&frost, &story, pose).unwrap();
        // The dense cache key excludes progress/source frontier, but cannot
        // be reused across a different immutable adapter or body orientation.
        let same=DenseRoadKey::new(&adapter,pose);
        assert_eq!(same,DenseRoadKey::new(&adapter,pose));
        let other_pose=MapPlayerPose::new(home.direction,-home.access_heading).unwrap();
        assert_ne!(same,DenseRoadKey::new(&adapter,other_pose));
        let second_adapter=GlobalMapAdapter::new(&layout,&frost,&settings,17).unwrap();
        assert_ne!(same,DenseRoadKey::new(&second_adapter,pose));
        drop(second_adapter);
        let probes = adapter.frost_probes(&frost).unwrap();
        let before = rasterize(&adapter, &first, &probes).unwrap();
        assert!(before.projection.matches(&first));
        let mut stale=first.clone();stale.source_sequence+=1;
        assert!(!before.projection.matches(&stale));
        stale=first.clone();stale.player=MapPlayerPose::new(first.player.direction,-first.player.heading).unwrap();
        assert!(!before.projection.matches(&stale));
        // Actual raster center represents the confirmed body direction.
        let ping=LocalMapPing{world:first.story.world,direction:before.projection.direction_at(Vec2::new(0.25,0.5)).unwrap()};
        assert!(ping.direction().distance(first.player.direction)<1e-8);
        let mut marked=rasterize(&adapter,&first,&probes).unwrap();
        draw_local_ping(&mut marked,ping);
        assert_ne!(before.pixels,marked.pixels);
        assert_eq!(before.markers,marked.markers);
        assert_eq!(before.stats,marked.stats);
        assert_eq!(before.stats.restored_markers, 0);
        assert_eq!(before.stats.thaw_probes, 0);
        assert!(before.stats.road_segments >= adapter.roads().len());
        assert_eq!(
            before
                .markers
                .iter()
                .map(|m| m.id)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            layout.villages().len()
        );
        // Real 98% milestone still has actual remaining frost. Mint and
        // rust ring coexist and this very same village stays the target.
        let (delta, prior) = frost
            .apply_disc_with_before(home.direction, home.clearing_radius_m + 4., 250)
            .unwrap();
        story.accept_host_delta(1, &frost, &delta, &prior).unwrap();
        let partial=adapter.host_frame(&frost,&story,pose).unwrap();
        assert_eq!(partial.story.villages_restored,1);
        assert_eq!(partial.nearest_remaining_village.unwrap().target,home.id);
        let partial_raster=rasterize(&adapter,&partial,&adapter.frost_probes(&frost).unwrap()).unwrap();
        let partial_marker=partial_raster.markers.iter().find(|m|m.homebase).unwrap();
        assert!(partial_marker.restored&&partial_marker.has_remaining&&partial_marker.nearest);
        let x=partial_marker.pixel.x.round() as usize+7;let y=partial_marker.pixel.y.round() as usize;
        let pixel=4*(y*W as usize+x);
        assert_eq!(&partial_raster.pixels[pixel..pixel+4],&RUST);
        assert!(labels(&partial,MapUiLanguage::German).nearest.contains("Dorfrest"));
        // Actual final five frost levels, then probe cap for dot rendering.
        let (delta,prior)=frost.apply_disc_with_before(home.direction,home.clearing_radius_m+4.,5).unwrap();
        story.accept_host_delta(2,&frost,&delta,&prior).unwrap();
        let (delta, prior) = frost.apply_disc_with_before(DVec3::Y, 8., 255).unwrap();
        story.accept_host_delta(3, &frost, &delta, &prior).unwrap();
        let frame = adapter.host_frame(&frost, &story, pose).unwrap();
        assert_eq!(frame.story.villages_restored, 1);
        assert_ne!(frame.nearest_remaining_village.unwrap().target, home.id);
        let probes = adapter.frost_probes(&frost).unwrap();
        let after = rasterize(&adapter, &frame, &probes).unwrap();
        assert_eq!(after.stats.restored_markers, 1);
        assert!(after.stats.thaw_probes > 0);
        assert_ne!(after.pixels, before.pixels);
        assert_eq!(after.pixels.len(), W as usize * H as usize * 4);
        let home_marker = after.markers.iter().find(|m| m.homebase).unwrap();
        assert!(home_marker.restored&&!home_marker.has_remaining&&!home_marker.nearest);
        assert_eq!(
            after.marker_at(home_marker.pixel / Vec2::new(W as f32, H as f32)),
            Some(home.id)
        );
        let snapshot = story.checkpoint(&frost, frost.thawed_area_m2()).unwrap();
        let replica = FrostSurface::from_snapshot(frost.snapshot()).unwrap();
        let guest =
            GlobalStoryView::from_host_snapshot(&layout, &replica, &settings, snapshot).unwrap();
        let guest_frame = adapter.guest_frame(&replica, &guest, pose).unwrap();
        assert_eq!(frame, guest_frame);
        assert_eq!(
            after.pixels,
            rasterize(
                &adapter,
                &guest_frame,
                &adapter.frost_probes(&replica).unwrap()
            )
            .unwrap()
            .pixels
        );
        let german = labels(&frame, MapUiLanguage::German);
        assert!(german.metrics.contains("1/24 Dörfer"));
        assert!(
            german.nearest.contains(
                &frame
                    .nearest_remaining_village
                    .unwrap()
                    .target
                    .0
                    .to_string()
            )
        );
        assert!(german.home.contains("hier"));
        assert!(german.footer.contains("keine Flächenabdeckung"));
        let english = labels(&frame, MapUiLanguage::English);
        assert!(english.metrics.contains("1/24 villages restored"));
        assert_eq!(
            german.legend,
            "Mint: wiederhergestellt · Rostring: Restfläche · Quadrat: Basis · Goldring: nächster Rest"
        );
        assert_eq!(
            english.legend,
            "Mint: restored · Rust ring: remaining · Square: homebase · Gold ring: next remaining"
        );
        // Isolated UI label branches only: do not present these synthetic
        // snapshots as a real planet thaw run or feed them back to story.
        let mut outside=frame.clone();outside.nearest_remaining_village=None;
        for v in &mut outside.villages{v.remaining=AreaUnits::ZERO;}
        assert!(labels(&outside,MapUiLanguage::German).nearest.contains("außerhalb"));
        assert!(!labels(&outside,MapUiLanguage::English).nearest.contains("completely thawed"));
        outside.remaining=AreaUnits::ZERO;outside.story.planet_thawed=outside.story.planet_total;outside.story.planet_restored=true;
        assert_eq!(labels(&outside,MapUiLanguage::German).nearest,"Planet vollständig eisfrei");
        assert_eq!(labels(&outside,MapUiLanguage::English).nearest,"Planet completely thawed");
        let safe = MapOverlayLayout::for_viewport(Vec2::new(1280., 720.)).unwrap();
        let wide = MapOverlayLayout::for_viewport(Vec2::new(3440., 1440.)).unwrap();
        for (v, l) in [
            (Vec2::new(1280., 720.), safe),
            (Vec2::new(3440., 1440.), wide),
        ] {
            assert!(l.panel.x <= v.x - 32. && l.panel.y <= v.y - 32.);
            assert_eq!(l.map_size.x, 2. * l.map_size.y);
            assert!(l.map_origin.x >= 0. && l.map_origin.x + l.map_size.x <= l.panel.x);
        }
        let asset_root = PathBuf::from(
            std::env::var_os("FOREST_MAP_ASSET_ROOT")
                .or_else(|| std::env::var_os("FOREST_ASSET_ROOT"))
                .expect("provide exact verified map asset stage"),
        );
        let mut app = App::new();
        // Actual Bevy PNG/TTF loaders, identical decoding implementations as
        // the native game; no RenderPlugin, GPU device or fake handle insertion.
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin {
                file_path: asset_root.to_string_lossy().into_owned(),
                ..default()
            },
        ))
        .init_asset::<Image>()
        .register_asset_loader(ImageLoader::new(CompressedImageFormats::NONE))
        .init_asset::<Font>()
        .init_asset_loader::<FontLoader>();
        let mut ui = GlobalMapUi::spawn(app.world_mut()).unwrap();
        assert_eq!(
            app.world().get::<Node>(ui.root).unwrap().display,
            Display::None
        );
        assert!(
            !ui.refresh(
                app.world_mut(),
                &adapter,
                &frost,
                &frame,
                Vec2::new(1280., 720.),
                1.
            )
            .unwrap()
        );
        ui.set_open(app.world_mut(), true);
        ui.set_close_hint(Some("Esc".into()));
        assert_eq!(ui.asset_state(app.world()), MapUiAssetState::Pending);
        assert!(
            !ui.refresh(
                app.world_mut(),
                &adapter,
                &frost,
                &frame,
                Vec2::new(1280., 720.),
                0.
            )
            .unwrap()
        );
        assert_eq!(
            app.world().get::<Node>(ui.root).unwrap().display,
            Display::None
        );
        wait_assets(&mut app, &ui, MapUiAssetState::Ready);
        let w = app.world_mut();
        assert!(
            ui.refresh(w, &adapter, &frost, &frame, Vec2::new(1280., 720.), 0.)
                .unwrap()
        );
        assert_eq!(w.get::<Node>(ui.root).unwrap().display, Display::Flex);
        assert_eq!(w.get::<Text>(ui.texts[1]).unwrap().0, german.metrics);
        assert_eq!(w.get::<Text>(ui.texts[4]).unwrap().0, german.legend);
        assert_eq!(
            w.resource::<Assets<Image>>()
                .get(&ui.image)
                .unwrap()
                .data
                .as_ref()
                .unwrap(),
            &after.pixels
        );
        assert_eq!(
            ui.marker_at(home_marker.pixel / Vec2::new(W as f32, H as f32)),
            Some(home.id)
        );
        assert!(
            !ui.refresh(w, &adapter, &frost, &frame, Vec2::new(1280., 720.), 0.05)
                .unwrap()
        );
        // A confirmed ping can arrive while closed. Repeating it does not
        // retrigger raster work. Expiration leaves the user's own mark alone.
        let viewport = Vec2::new(1280., 720.);
        let target = LocalMapPing::partner(&adapter, -pose.direction).unwrap();
        assert!(LocalMapPing::partner(&adapter, DVec3::ZERO).is_none());
        assert!(LocalMapPing::partner(&adapter, DVec3::splat(f64::NAN)).is_none());
        ui.set_open(w, false);
        w.insert_resource(ui);
        partner_ping(w, Some(target));
        let mut ui = w.remove_resource::<GlobalMapUi>().unwrap();
        ui.set_open(w, true);
        assert!(
            ui.refresh(w, &adapter, &frost, &frame, viewport, 0.)
                .unwrap()
        );
        assert!(w.get::<Text>(ui.texts[7]).unwrap().0.contains("Wimpel"));
        w.insert_resource(ui);
        partner_ping(w, Some(target));
        let mut ui = w.remove_resource::<GlobalMapUi>().unwrap();
        assert!(
            !ui.refresh(w, &adapter, &frost, &frame, viewport, 0.)
                .unwrap()
        );
        let local = ui
            .set_local_ping_from_raster(Vec2::new(0.75, 0.5), &frame, viewport)
            .unwrap();
        assert!(
            ui.refresh(w, &adapter, &frost, &frame, viewport, 0.)
                .unwrap()
        );
        assert!(w.get::<Text>(ui.texts[7]).unwrap().0.contains("Raute"));
        w.insert_resource(ui);
        partner_ping(w, None);
        let mut ui = w.remove_resource::<GlobalMapUi>().unwrap();
        assert!(
            ui.refresh(w, &adapter, &frost, &frame, viewport, 0.)
                .unwrap()
        );
        assert_eq!(ui.local_ping(), Some(local));
        assert!(!w.get::<Text>(ui.texts[7]).unwrap().0.contains("Wimpel"));
        assert!(ui.clear_local_ping());
        ui.set_language(MapUiLanguage::English);
        assert!(
            ui.refresh(
                w,
                &adapter,
                &replica,
                &guest_frame,
                Vec2::new(3440., 1440.),
                0.
            )
            .unwrap()
        );
        assert_eq!(w.get::<Text>(ui.texts[1]).unwrap().0, english.metrics);
        assert_eq!(w.get::<Text>(ui.texts[4]).unwrap().0, english.legend);
        assert_eq!(ui.layout(), Some(wide));
        let icon_entities = check_loaded_assets(w, &ui, &asset_root);
        // Lifecycle-only witness: even a populated dense-layer cache must
        // never survive explicit close or a later adapter/rejoin lifetime.
        ui.dense_roads=Some(DenseRoadLayer{key:DenseRoadKey::new(&adapter,pose),pixels:vec![0;MAP_PIXELS].into_boxed_slice(),visible_edges:0});
        ui.set_open(w, false);
        assert!(ui.dense_roads.is_none());
        assert_eq!(w.get::<Node>(ui.root).unwrap().display, Display::None);
        assert!(
            !ui.refresh(w, &adapter, &frost, &frame, Vec2::new(1280., 720.), 1.)
                .unwrap()
        );
        assert!(ui.marker_at(Vec2::splat(0.5)).is_none());
        // Fault injection through the actual missing-file AssetServer loader;
        // the verified stage is read-only and no real source PNG is modified.
        let retained_icon = ui.required_icons[0].clone();
        let missing: Handle<Image> = w
            .resource::<AssetServer>()
            .load("studio/cozy/icons/status/raster/__missing_e265_required_icon__.png");
        let e = icon_entities
            .iter()
            .copied()
            .find(|e| w.get::<MapUiIcon>(*e).unwrap().0 == 0)
            .unwrap();
        w.get_mut::<ImageNode>(e).unwrap().image = missing.clone();
        ui.required_icons[0] = missing;
        ui.set_open(w, true);
        wait_assets(&mut app, &ui, MapUiAssetState::Failed);
        let w = app.world_mut();
        assert!(
            ui.refresh(w, &adapter, &frost, &frame, Vec2::new(1280., 720.), 0.)
                .is_err()
        );
        assert!(!ui.is_open());
        assert_eq!(w.get::<Node>(ui.root).unwrap().display, Display::None);
        let texture = ui.image.clone();
        let mut entities = vec![ui.root, ui.panel, ui.map];
        entities.extend(ui.texts);
        entities.extend(icon_entities);
        ui.despawn(w);
        assert!(entities.iter().all(|e| w.get_entity(*e).is_err()));
        assert!(w.resource::<Assets<Image>>().get(&texture).is_none());
        assert!(
            w.resource::<Assets<Image>>().get(&retained_icon).is_some(),
            "shared approved icon must not be deleted on teardown"
        );
        println!(
            "E265_MAP_ASSET_GATE loaded_real_png=3/3 pixels_exact=true fonts_real=2/2 byte_exact=true pending_hidden=true missing_failed_closed=true teardown_entities={} shared_asset_preserved=true",
            entities.len()
        );
        println!(
            "E265_NATIVE_MAP_UI roads={} hemisphere_segments={} village_markers={} restored={} exact_thaw_points={} 720p={}x{} ultrawide={}x{} guest_pixels_identical=true",
            adapter.roads().len(),
            after.stats.road_segments,
            after.stats.marker_count,
            after.stats.restored_markers,
            after.stats.thaw_probes,
            safe.panel.x,
            safe.panel.y,
            wide.panel.x,
            wide.panel.y
        );
        // Presentation-only detached-anchor fixture on this same real story
        // and frost. No extra expensive Homebase placement or claimed import
        // proof; the production constructor requires its actual frozen plan.
        let angle=180./layout.radius_m();
        let detached=(home.direction*angle.cos()+home.access_heading*angle.sin()).normalize();
        adapter.detached_marker_fixture(detached);
        let normal=adapter.host_frame(&frost,&story,pose).unwrap();
        assert_eq!(normal.homebase.village,None);
        assert_eq!(normal.homebase.direction,detached);
        assert!((normal.homebase.distance_m-180.).abs()<1e-8);
        assert_eq!(normal.story,frame.story);
        assert_eq!(normal.villages,frame.villages);
        assert_eq!(normal.nearest_remaining_village,frame.nearest_remaining_village);
        let normal_raster=rasterize(&adapter,&normal,&probes).unwrap();
        assert_eq!(normal_raster.stats.restored_markers,after.stats.restored_markers);
        assert_eq!(normal_raster.stats.marker_count,after.stats.marker_count);
        assert!(normal_raster.markers.iter().all(|m|!m.homebase));
        assert_eq!(normal_raster.standalone_homebase_pixels.len(),1);
        let base_pixel=normal_raster.standalone_homebase_pixels[0];
        let x=base_pixel.x.round() as usize;let y=base_pixel.y.round() as usize;
        let i=4*(y*W as usize+x);
        assert_eq!(&normal_raster.pixels[i..i+4],&INK);
        assert_eq!(normal_raster.marker_at(base_pixel/Vec2::new(W as f32,H as f32)),None);
        assert!(labels(&normal,MapUiLanguage::English).home.contains("180 m"));
        assert!(rasterize(&adapter,&frame,&probes).is_err()); // old base read now foreign
        assert!(adapter.guest_frame(&replica,&guest,pose).is_err()); // normal Guest not authenticated
    }
}
