//! Separate bounded fixed-field snapshot encoding for explicit compact frost
//! owners. Legacy FrostSnapshot/ThawDelta postcard formats are untouched.
//! The caller supplies the actual selected physical shape and outer profile;
//! this checksum is corruption detection, not network authentication.
use super::{CompactFrostLimits, CompactFrostSnapshot, ClearRun, FrostFace, FrostSurface,
    FrostTileKey, FrostTileSnapshot, FrostTileState, COMPACT_FROST_SNAPSHOT_VERSION,
    compact_frost_snapshot_version,
    FULL_FROST, MAX_FACE_RESOLUTION, TILE_EDGE};

pub const MAX_COMPACT_FROST_CODEC_BYTES: usize = 64 * 1024 * 1024;
// FRCMP001 (v1): historical 9-byte run, two LE u32 endpoints.
// FRCMP002 (v2): wide 13-byte run, LE u32 start and LE u64 exclusive end.
// In either format all tile coordinates remain u32 and the same 40-byte
// header/checksum scheme binds the selected physical shape and version.
const MAGIC: [u8; 8] = *b"FRCMP001";
const WIDE_MAGIC: [u8; 8] = *b"FRCMP002";
const HEADER_BYTES: usize = 40;
const CHECKSUM_AT: usize = 32;
const RUN_BYTES: usize = 9;
const WIDE_RUN_BYTES: usize = 13;
const KEY_BYTES: usize = 9;

#[derive(Clone, Copy)]
struct Shape {
    radius: f64,
    resolution: u32,
    side: u32,
    leaf_len: usize,
}
impl Shape {
    fn new(radius: f64, resolution: u32) -> Result<Self, String> {
        if !radius.is_finite() || radius <= 0.0
            || !(4.0 * std::f64::consts::PI * radius * radius).is_finite()
            || radius * radius <= 0.0
            || !resolution.is_power_of_two() || resolution > MAX_FACE_RESOLUTION
        {
            return Err("invalid actual compact frost shape".into());
        }
        let edge = resolution.min(TILE_EDGE);
        let side = resolution / edge;
        if usize::try_from(6 * u64::from(side) * u64::from(side)).is_err() {
            return Err("compact raster exceeds platform count capacity".into());
        }
        Ok(Self { radius, resolution, side, leaf_len:(edge * edge) as usize })
    }

    fn version(self) -> u16 { compact_frost_snapshot_version(self.resolution) }
    fn magic(self) -> [u8; 8] {
        if self.version() == COMPACT_FROST_SNAPSHOT_VERSION { MAGIC } else { WIDE_MAGIC }
    }
    fn run_bytes(self) -> usize {
        if self.magic() == MAGIC { RUN_BYTES } else { WIDE_RUN_BYTES }
    }
    fn face_end(self) -> u64 { u64::from(self.side) * u64::from(self.side) }

    fn bounded_size(
        self, runs: usize, mixed: usize, limits: CompactFrostLimits, max_bytes: usize,
    ) -> Result<usize, String> {
        let leaf_bytes = mixed.checked_mul(self.leaf_len).ok_or("compact mixed byte overflow")?;
        if runs > limits.clear_runs || mixed > limits.mixed_tiles || leaf_bytes > limits.mixed_bytes
            || u32::try_from(runs).is_err() || u32::try_from(mixed).is_err()
        {
            return Err("compact Frost codec row/byte bound exceeded".into());
        }
        let total=HEADER_BYTES.checked_add(runs.checked_mul(self.run_bytes()).ok_or("clear-run byte overflow")?)
            .and_then(|n| n.checked_add(mixed.checked_mul(KEY_BYTES + self.leaf_len)?))
            .ok_or("compact frost frame size overflow")?;
        if total > max_bytes.min(MAX_COMPACT_FROST_CODEC_BYTES) {
            return Err("compact frost frame exceeds byte bound".into());
        }
        Ok(total)
    }
}
fn face_id(face: FrostFace) -> u8 {
    // Explicit stable encoding independent of Rust's enum representation.
    match face {
        FrostFace::PosX => 0, FrostFace::NegX => 1,
        FrostFace::PosY => 2, FrostFace::NegY => 3,
        FrostFace::PosZ => 4, FrostFace::NegZ => 5,
    }
}
fn read_face(id: u8) -> Result<FrostFace, String> {
    match id {
        0=>Ok(FrostFace::PosX),1=>Ok(FrostFace::NegX),
        2=>Ok(FrostFace::PosY),3=>Ok(FrostFace::NegY),
        4=>Ok(FrostFace::PosZ),5=>Ok(FrostFace::NegZ),
        _=>Err("invalid compact frost face".into()),
    }
}
fn word32(row: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(row[at..at+4].try_into().expect("bounded fixed-field row"))
}
fn word64(row: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(row[at..at+8].try_into().expect("bounded fixed-field u64"))
}
fn checksum(frame: &[u8]) -> u64 {
    // Bind header/shape/counts as well as payload, excluding the stored sum.
    frame[..CHECKSUM_AT].iter().chain(&frame[HEADER_BYTES..])
        .fold(0xcbf2_9ce4_8422_2325, |h,&b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}
fn run_at(bytes: &[u8], row: usize, shape: Shape) -> Result<ClearRun, String> {
    let stride = shape.run_bytes();
    let at = HEADER_BYTES + row * stride;
    let v=&bytes[at..at + stride];
    let end = if stride == RUN_BYTES { u64::from(word32(v,5)) } else { word64(v,5) };
    Ok(ClearRun {face:read_face(v[0])?,start_morton:u64::from(word32(v,1)),end_morton_exclusive:end})
}
fn key_at(bytes: &[u8], row_at: usize) -> Result<FrostTileKey, String> {
    let v=&bytes[row_at..row_at+KEY_BYTES];
    Ok(FrostTileKey {face:read_face(v[0])?,x:word32(v,1),y:word32(v,5)})
}

/// Encode only actual already-canonical compact state. Frame bounds are
/// preflighted before obtaining a copied compact row snapshot or output Vec.
/// No legacy snapshot/expanded clear leaves or arbitrary caller-authored rows.
pub fn encode_compact_frost(
    surface: &FrostSurface, limits: CompactFrostLimits, max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let shape=Shape::new(surface.radius_m(),surface.face_resolution())?;
    let storage=surface.compact_storage().ok_or("compact codec requires compact frost owner")?;
    let total=shape.bounded_size(storage.clear_runs,storage.mixed_tiles,limits,max_bytes)?;
    let snapshot=surface.compact_snapshot(limits)?;
    let mut bytes=Vec::with_capacity(total);
    bytes.extend(shape.magic());
    bytes.extend(shape.version().to_le_bytes());
    bytes.extend(0u16.to_le_bytes()); // reserved
    bytes.extend(shape.radius.to_bits().to_le_bytes());
    bytes.extend(shape.resolution.to_le_bytes());
    bytes.extend((storage.clear_runs as u32).to_le_bytes());
    bytes.extend((storage.mixed_tiles as u32).to_le_bytes());
    bytes.extend(0u64.to_le_bytes());
    for r in snapshot.clear_runs {
        bytes.push(face_id(r.face));
        bytes.extend(u32::try_from(r.start_morton).map_err(|_| "foreign compact start index")?.to_le_bytes());
        if shape.run_bytes() == RUN_BYTES {
            bytes.extend(u32::try_from(r.end_morton_exclusive).map_err(|_| "foreign compact v1 endpoint")?.to_le_bytes());
        } else {
            bytes.extend(r.end_morton_exclusive.to_le_bytes());
        }
    }
    for t in snapshot.mixed_tiles {
        let FrostTileState::Mixed(v)=t.state else{return Err("noncanonical compact owner leaf".into());};
        if v.len()!=shape.leaf_len{return Err("foreign compact owner leaf length".into());}
        bytes.push(face_id(t.key.face));bytes.extend(t.key.x.to_le_bytes());bytes.extend(t.key.y.to_le_bytes());
        bytes.extend(v);
    }
    if bytes.len()!=total{return Err("compact owner size changed during encode".into());}
    let sum=checksum(&bytes);
    bytes[CHECKSUM_AT..HEADER_BYTES].copy_from_slice(&sum.to_le_bytes());
    Ok(bytes)
}

/// Decode one complete bounded frame into detached compact state. Byte,
/// counts, expected world shape, checksum, ordering, scalar lengths and raw
/// clear/mixed disjointness are proven before *any* row/vector allocation.
/// This function never selects a runtime profile, pays or accepts a command.
pub fn decode_compact_frost(
    bytes: &[u8], expected_radius_m: f64, expected_face_resolution: u32,
    limits: CompactFrostLimits, max_bytes: usize,
) -> Result<FrostSurface, String> {
    if bytes.len()<HEADER_BYTES||bytes.len()>max_bytes.min(MAX_COMPACT_FROST_CODEC_BYTES) {
        return Err("truncated or oversized compact frost frame".into());
    }
    let shape=Shape::new(f64::from_bits(word64(bytes,12)),word32(bytes,20))?;
    // Never auto-upgrade a v1 frame or accept a v2 header for an old raster.
    if bytes[..8]!=shape.magic()
        ||u16::from_le_bytes(bytes[8..10].try_into().unwrap())!=shape.version()
        ||bytes[10..12]!=[0;2]
    {
        return Err("foreign compact frost codec/version/flags".into());
    }
    if shape.radius.to_bits()!=expected_radius_m.to_bits()||shape.resolution!=expected_face_resolution {
        return Err("foreign actual compact frost shape".into());
    }
    let runs=word32(bytes,24) as usize;let mixed=word32(bytes,28) as usize;
    let total=shape.bounded_size(runs,mixed,limits,max_bytes)?;
    if bytes.len()!=total||word64(bytes,CHECKSUM_AT)!=checksum(bytes) {
        return Err("compact frost exact frame size/checksum mismatch".into());
    }

    // Checked fixed size above guarantees all subsequent raw offsets fit.
    let mut prior=None::<ClearRun>;
    for i in 0..runs {
        let r=run_at(bytes,i,shape)?;
        if r.start_morton>=r.end_morton_exclusive||r.end_morton_exclusive>shape.face_end()
            ||prior.is_some_and(|p|r.face<p.face||
                r.face==p.face&&r.start_morton<=p.end_morton_exclusive)
        {
            return Err("noncanonical compact clear-run rows".into());
        }
        prior=Some(r);
    }
    let chart=super::clear_runs::ClearRuns::new(shape.side)?;
    let mixed_at=HEADER_BYTES+runs*shape.run_bytes();
    let stride=KEY_BYTES+shape.leaf_len;
    let mut prior_key=None;
    for i in 0..mixed {
        let at=mixed_at+i*stride;let key=key_at(bytes,at)?;
        let code=chart.code_for(key).ok_or("invalid compact mixed key")?;
        if prior_key.is_some_and(|p|key<=p){return Err("noncanonical compact mixed order".into());}
        prior_key=Some(key);
        let values=&bytes[at+KEY_BYTES..at+stride];
        if values.iter().all(|&v|v==0)||values.iter().all(|&v|v==FULL_FROST){
            return Err("noncanonical compact mixed scalar leaf".into());
        }
        // Raw binary search, no independent map allocation. All run rows
        // were validated above. Find last start <= current tile code.
        let(mut lo,mut hi)=(0,runs);
        while lo<hi {
            let mid=lo+(hi-lo)/2;let r=run_at(bytes,mid,shape)?;
            if (r.face,r.start_morton)<=(key.face,code){lo=mid+1;}else{hi=mid;}
        }
        if lo>0{
            let r=run_at(bytes,lo-1,shape)?;
            if r.face==key.face&&r.end_morton_exclusive>code{
                return Err("compact mixed leaf overlaps full clear run".into());
            }
        }
    }

    let mut clear_runs=Vec::with_capacity(runs);
    for i in 0..runs{clear_runs.push(run_at(bytes,i,shape)?);}
    let mut mixed_tiles=Vec::with_capacity(mixed);
    for i in 0..mixed{
        let at=mixed_at+i*stride;
        mixed_tiles.push(FrostTileSnapshot{key:key_at(bytes,at)?,
            state:FrostTileState::Mixed(bytes[at+KEY_BYTES..at+stride].to_vec())});
    }
    // Same exact canonical store validation is retained as a second boundary,
    // with no mutation of any live authority.
    FrostSurface::from_compact_snapshot(CompactFrostSnapshot{
        version:shape.version(),radius_m:shape.radius,face_resolution:shape.resolution,
        clear_runs,mixed_tiles,
    },limits)
}

#[cfg(test)]
mod tests{
    use super::*;
    use bevy::math::DVec3;
    use super::super::FINE_FACE_RESOLUTION;
    fn limits()->CompactFrostLimits{CompactFrostLimits{clear_runs:64,mixed_tiles:64,mixed_bytes:64*256}}
    fn encode(s:&FrostSurface)->Vec<u8>{encode_compact_frost(s,limits(),MAX_COMPACT_FROST_CODEC_BYTES).unwrap()}
    fn decode(b:&[u8],r:f64,res:u32)->Result<FrostSurface,String>{decode_compact_frost(b,r,res,limits(),MAX_COMPACT_FROST_CODEC_BYTES)}
    fn recalc(bytes:&mut[u8]){let sum=checksum(bytes);bytes[CHECKSUM_AT..HEADER_BYTES].copy_from_slice(&sum.to_le_bytes());}
    #[test]
    fn exact_full_fine_planet_fixed_six_row_frame(){
        let side=FINE_FACE_RESOLUTION/TILE_EDGE;
        let s=FrostSurface::from_compact_snapshot(CompactFrostSnapshot{
            version:COMPACT_FROST_SNAPSHOT_VERSION,radius_m:2000.,face_resolution:FINE_FACE_RESOLUTION,
            clear_runs:FrostFace::ALL.map(|face|ClearRun{face,start_morton:0,end_morton_exclusive:u64::from(side)*u64::from(side)}).to_vec(),
            mixed_tiles:Vec::new(),
        },limits()).unwrap();
        let b=encode(&s);assert_eq!(b.len(),94);
        assert_eq!(&b[..8], b"FRCMP001");
        assert_eq!(word64(&b,CHECKSUM_AT),0xd8f8a2a703433e8d); // frozen old 94-byte frame
        assert_eq!(&b[8..12], &[1,0,0,0]);
        let loaded=decode(&b,2000.,FINE_FACE_RESOLUTION).unwrap();
        assert_eq!(loaded.stored_tiles(),1_610_612_736);
        assert_eq!(encode(&loaded),b);
        assert!(decode(&b,2001.,FINE_FACE_RESOLUTION).is_err());
        assert!(decode_compact_frost(&b,2000.,FINE_FACE_RESOLUTION,limits(),93).is_err());
        assert!(encode_compact_frost(&s,limits(),93).is_err());
    }
    #[test]
    fn wide_whole_face_and_final_morton_leaf_roundtrip_and_version_rejection(){
        use super::super::{LARGE_FACE_RESOLUTION, WIDE_COMPACT_FROST_SNAPSHOT_VERSION};
        let res=LARGE_FACE_RESOLUTION; let radius=6250.; let side=res/TILE_EDGE;
        let end=1u64<<32;
        let mut snapshot=CompactFrostSnapshot{
            version:WIDE_COMPACT_FROST_SNAPSHOT_VERSION,radius_m:radius,face_resolution:res,
            clear_runs:FrostFace::ALL.map(|face|ClearRun{face,start_morton:0,end_morton_exclusive:end}).to_vec(),
            mixed_tiles:Vec::new(),
        };
        // Every face, including final x/y = u16::MAX, fits in six intervals.
        let full=FrostSurface::from_compact_snapshot(snapshot.clone(),limits()).unwrap();
        assert_eq!(full.compact_storage().unwrap().clear_tiles,6*end);
        assert_eq!(full.allocated_frost_bytes(),0);
        let b=encode(&full); assert_eq!(b.len(),118); assert_eq!(&b[..8],b"FRCMP002");
        assert_eq!(encode(&decode(&b,radius,res).unwrap()),b);
        assert!(decode(&b,2000.,FINE_FACE_RESOLUTION).is_err());
        assert!(decode_compact_frost(&b,radius,res,limits(),117).is_err());
        let mut wrong=b.clone(); wrong[..8].copy_from_slice(b"FRCMP001");
        wrong[8..10].copy_from_slice(&COMPACT_FROST_SNAPSHOT_VERSION.to_le_bytes());
        recalc(&mut wrong); assert!(decode(&wrong,radius,res).is_err());
        let mut wrong=b.clone(); wrong[HEADER_BYTES+5..HEADER_BYTES+13].copy_from_slice(&(end+1).to_le_bytes());
        recalc(&mut wrong); assert!(decode(&wrong,radius,res).is_err());
        snapshot.clear_runs[5].end_morton_exclusive-=1;
        let last=FrostTileKey{face:FrostFace::NegZ,x:side-1,y:side-1};
        let mut values=vec![FULL_FROST;256]; values[255]=0;
        snapshot.mixed_tiles.push(FrostTileSnapshot{key:last,state:FrostTileState::Mixed(values)});
        let surface=FrostSurface::from_compact_snapshot(snapshot.clone(),limits()).unwrap();
        assert_eq!(surface.first_compact_uncovered(None),Ok(Some(last)));
        let b=encode(&surface);assert_eq!(decode(&b,radius,res).unwrap().compact_snapshot(limits()).unwrap(),snapshot);
        snapshot.version=COMPACT_FROST_SNAPSHOT_VERSION;
        assert!(FrostSurface::from_compact_snapshot(snapshot,limits()).is_err());
    }
    #[test]
    fn mixed_clear_roundtrip_and_predecode_rejections(){
        let mut s=FrostSurface::new_compact(20.,32).unwrap();
        s.apply_disc(DVec3::X,0.00000000001,51).unwrap();
        // Full visible authoritative part without a whole fine face scan.
        s.apply_disc(DVec3::NEG_Y,30.,255).unwrap();
        let b=encode(&s);
        let loaded=decode(&b,20.,32).unwrap();
        assert_eq!(encode(&loaded),b);
        assert_eq!(loaded.compact_snapshot(limits()).unwrap(),s.compact_snapshot(limits()).unwrap());
        assert!(encode_compact_frost(&FrostSurface::new(20.,32).unwrap(),limits(),1024).is_err());
        let mut wrong=b.clone();wrong[24..28].copy_from_slice(&u32::MAX.to_le_bytes());recalc(&mut wrong);
        assert!(decode(&wrong,20.,32).is_err());
        let mut wrong=b.clone();wrong[10]=1;recalc(&mut wrong);
        assert!(decode(&wrong,20.,32).is_err());
        let mut wrong=b.clone();wrong.push(0);recalc(&mut wrong);
        assert!(decode(&wrong,20.,32).is_err());
        let mut wrong=b.clone();let last=wrong.len()-1;wrong[last]^=1;
        assert!(decode(&wrong,20.,32).is_err());
        let runs=word32(&b,24) as usize;let mixed=word32(&b,28) as usize;
        assert!(runs>0&&mixed>0);
        let mut wrong=b.clone();wrong[HEADER_BYTES]=6;recalc(&mut wrong);
        assert!(decode(&wrong,20.,32).is_err());
        {
            let at=HEADER_BYTES+runs*RUN_BYTES;
            let mut wrong=b.clone();wrong[at+KEY_BYTES..at+KEY_BYTES+256].fill(FULL_FROST);recalc(&mut wrong);
            assert!(decode(&wrong,20.,32).is_err());
            // Use genuinely covered coordinate from the actual first run.
            let run=run_at(&b,0,Shape::new(20.,32).unwrap()).unwrap();
            let key=super::super::clear_runs::ClearRuns::new(2).unwrap().key_for(run.face,run.start_morton).unwrap();
            let mut wrong=b.clone();wrong[at]=face_id(key.face);
            wrong[at+1..at+5].copy_from_slice(&key.x.to_le_bytes());
            wrong[at+5..at+9].copy_from_slice(&key.y.to_le_bytes());recalc(&mut wrong);
            assert!(decode(&wrong,20.,32).is_err());
        }
    }
}
