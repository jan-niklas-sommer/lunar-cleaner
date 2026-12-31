//! Explicit E289 paged canonical ground stream. Bounded records and a
//! complete ordered seal; no total payload Vec, dense grid, old snapshot
//! row caps, automatic legacy fallback or independent payout authority.
//! Local file corruption detection is not authenticated transport; wire
//! peers must independently bind these actual row cuts to their real lease.
use super::{ClearRun,CompactFrostStorage,FrostFace,FrostSurface,FrostTileKey,FULL_FROST};
use std::io::{Read,Write};

pub const MAX_PAGED_FROST_FRAME_BYTES:usize=256*1024;
const MAGIC:[u8;8]=*b"FRPGF001";
const FORMAT:u16=1;
const HEADER:usize=104;
const HEADER_SUM:usize=96;
const PAGE_HEADER:usize=36;
const PAGE_SUM:usize=28;
const PAYLOAD:usize=MAX_PAGED_FROST_FRAME_BYTES-PAGE_HEADER;
const CLEAR_ROW:usize=17;
const MIXED_KEY:usize=9;
const RUNS:u8=1;
const MIXED:u8=2;
const SEAL:u8=3;
const SEAL_LEN:usize=40;
const FNV:u64=0xcbf2_9ce4_8422_2325;
fn hash(mut h:u64,bytes:&[u8])->u64{
    for &b in bytes{h=(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);}
    h
}
fn word32(row:&[u8],at:usize)->u32{u32::from_le_bytes(row[at..at+4].try_into().expect("checked fixed row"))}
fn word64(row:&[u8],at:usize)->u64{u64::from_le_bytes(row[at..at+8].try_into().expect("checked fixed row"))}
fn face_id(f:FrostFace)->u8{match f{FrostFace::PosX=>0,FrostFace::NegX=>1,FrostFace::PosY=>2,FrostFace::NegY=>3,FrostFace::PosZ=>4,FrostFace::NegZ=>5}}
fn face(id:u8)->Result<FrostFace,String>{FrostFace::ALL.get(id as usize).copied().ok_or("foreign paged frost face".into())}
fn io_error(e:std::io::Error)->String{format!("paged frost stream: {e}")}

/// Actual independently selected outer checkpoint identity and paid/source
/// frontier; all five fields are sealed in this ground stream. Ground alone
/// grants no wallet, story, peer or object mutation.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct PagedFrostBinding{
    pub epoch:u64,
    pub profile:u64,
    pub source:u64,
    pub paid_value_bits:u64,
    pub paid_correction_bits:u64,
}
impl PagedFrostBinding {
    fn valid(self)->bool{
        self.epoch!=0&&self.profile!=0&&f64::from_bits(self.paid_value_bits).is_finite()
            &&f64::from_bits(self.paid_value_bits)>=0.&&f64::from_bits(self.paid_correction_bits).is_finite()
    }
}
/// Progressive detached restore storage only. Append the two disjoint
/// canonical row sequences in order. No gameplay APIs/receipt writer are
/// exposed; a failure cannot alter the live frost or paid frontier.
pub struct PagedFrostBuilder{
    surface:FrostSurface,
    previous_clear:Option<ClearRun>,
    previous_mixed:Option<(FrostFace,u64)>,
    mixed_phase:bool,
    failed:bool,
}
impl PagedFrostBuilder {
    pub fn new(radius:f64,resolution:u32)->Result<Self,String>{
        Ok(Self{surface:FrostSurface::new_compact(radius,resolution)?,previous_clear:None,
            previous_mixed:None,mixed_phase:false,failed:false})
    }
    pub fn append_clear(&mut self,row:ClearRun)->Result<(),String>{
        if self.failed||self.mixed_phase||self.previous_clear.is_some_and(|p|row.face<p.face||
            row.face==p.face&&row.start_morton<=p.end_morton_exclusive){
            self.failed=true;return Err("noncanonical or late paged clear row".into());
        }
        if let Err(e)=self.surface.tiles.append_paged_clear(row){self.failed=true;return Err(e.into());}
        self.previous_clear=Some(row);Ok(())
    }
    pub fn append_mixed(&mut self,key:FrostTileKey,values:Vec<u8>)->Result<(),String>{
        if self.failed{return Err("paged restore already rejected".into());}
        self.mixed_phase=true;
        let Some(code)=self.surface.compact_morton_key(key)else{self.failed=true;return Err("foreign paged mixed key".into());};
        let order=(key.face,code);
        if self.previous_mixed.is_some_and(|p|order<=p){
            self.failed=true;return Err("noncanonical paged mixed order".into());
        }
        if let Err(e)=self.surface.tiles.append_paged_mixed(key,values){self.failed=true;return Err(e.into());}
        self.previous_mixed=Some(order);Ok(())
    }
    pub fn storage(&self)->CompactFrostStorage{self.surface.compact_storage().expect("detached compact surface")}
    pub fn finish(self,expected:CompactFrostStorage)->Result<FrostSurface,String>{
        if self.failed||self.surface.compact_storage()!=Some(expected){
            return Err("unsealed paged frost counts or failed detached input".into());
        }
        Ok(self.surface)
    }
}
#[derive(Clone,Copy)]
struct Manifest{binding:PagedFrostBinding,radius:f64,resolution:u32,leaf:usize,storage:CompactFrostStorage}
impl Manifest{
    fn new(binding:PagedFrostBinding,radius:f64,resolution:u32,storage:CompactFrostStorage)->Result<Self,String>{
        let shape=FrostSurface::new_compact(radius,resolution)?;
        let leaf=(shape.tile_edge()*shape.tile_edge())as usize;
        let side=u64::from(resolution/shape.tile_edge());
        let total=6*side*side;
        let mixed=u64::try_from(storage.mixed_tiles).map_err(|_|"paged mixed count")?;
        if !binding.valid()||storage.clear_runs as u64>storage.clear_tiles
            ||storage.clear_tiles.checked_add(mixed).is_none_or(|n|n>total)
            ||storage.mixed_tiles.checked_mul(leaf)!=Some(storage.mixed_bytes)
            ||binding.source==0&&(storage.clear_tiles!=0||mixed!=0||binding.paid_value_bits!=0||binding.paid_correction_bits!=0)
        {return Err("invalid actual paged frost manifest shape/count/frontier".into());}
        Ok(Self{binding,radius,resolution,leaf,storage})
    }
    fn header(self)->[u8;HEADER]{
        let mut h=[0;HEADER];h[..8].copy_from_slice(&MAGIC);h[8..10].copy_from_slice(&FORMAT.to_le_bytes());
        for(i,v)in [self.binding.epoch,self.binding.profile,self.binding.source,self.binding.paid_value_bits,self.binding.paid_correction_bits,self.radius.to_bits()].into_iter().enumerate(){
            h[12+i*8..20+i*8].copy_from_slice(&v.to_le_bytes());
        }
        h[60..64].copy_from_slice(&self.resolution.to_le_bytes());
        for(i,v)in [self.storage.clear_runs as u64,self.storage.clear_tiles,self.storage.mixed_tiles as u64,self.storage.mixed_bytes as u64].into_iter().enumerate(){
            h[64+i*8..72+i*8].copy_from_slice(&v.to_le_bytes());
        }
        let sum=hash(FNV,&h[..HEADER_SUM]);h[HEADER_SUM..].copy_from_slice(&sum.to_le_bytes());h
    }
    fn parse(h:&[u8;HEADER],expected:PagedFrostBinding,radius:f64,resolution:u32)->Result<Self,String>{
        if h[..8]!=MAGIC||u16::from_le_bytes(h[8..10].try_into().unwrap())!=FORMAT
            ||h[10..12]!=[0;2]||word64(h,HEADER_SUM)!=hash(FNV,&h[..HEADER_SUM]){
            return Err("foreign/corrupt paged frost manifest".into());
        }
        let binding=PagedFrostBinding{epoch:word64(h,12),profile:word64(h,20),source:word64(h,28),
            paid_value_bits:word64(h,36),paid_correction_bits:word64(h,44)};
        if binding!=expected||word64(h,52)!=radius.to_bits()||word32(h,60)!=resolution{
            return Err("foreign actual paged frost world/source/geometry".into());
        }
        let storage=CompactFrostStorage{
            clear_runs:usize::try_from(word64(h,64)).map_err(|_|"paged run platform count")?,
            clear_tiles:word64(h,72),mixed_tiles:usize::try_from(word64(h,80)).map_err(|_|"paged mixed platform count")?,
            mixed_bytes:usize::try_from(word64(h,88)).map_err(|_|"paged mixed platform bytes")?,
        };
        Self::new(binding,radius,resolution,storage)
    }
}
fn append_page(w:&mut impl Write,kind:u8,index:&mut u64,previous:&mut u64,rows:usize,payload:&[u8])->Result<(),String>{
    if payload.is_empty()||payload.len()>PAYLOAD||rows>u32::MAX as usize{return Err("paged frost frame bounds".into());}
    *index=index.checked_add(1).ok_or("paged index exhausted")?;
    let mut h=[0;PAGE_HEADER];h[0]=kind;h[4..12].copy_from_slice(&index.to_le_bytes());
    h[12..16].copy_from_slice(&(rows as u32).to_le_bytes());h[16..20].copy_from_slice(&(payload.len() as u32).to_le_bytes());
    h[20..28].copy_from_slice(&previous.to_le_bytes());
    let sum=hash(hash(*previous,&h[..PAGE_SUM]),payload);
    h[PAGE_SUM..].copy_from_slice(&sum.to_le_bytes());
    w.write_all(&h).and_then(|_|w.write_all(payload)).map_err(io_error)?;
    *previous=sum;Ok(())
}
fn seal(index:u64,storage:CompactFrostStorage)->[u8;SEAL_LEN]{
    let mut out=[0;SEAL_LEN];
    for(i,v)in [index,storage.clear_runs as u64,storage.clear_tiles,storage.mixed_tiles as u64,storage.mixed_bytes as u64].into_iter().enumerate(){
        out[i*8..(i+1)*8].copy_from_slice(&v.to_le_bytes());
    }
    out
}
/// One immutable actual source borrow (or cheap pinned cut) throughout the
/// complete stream. Memory is one bounded page plus the canonical existing
/// state, regardless of fragmented run/mixed row count.
pub fn write_paged_frost(mut w:impl Write,surface:&FrostSurface,binding:PagedFrostBinding)->Result<(),String>{
    let storage=surface.compact_storage().ok_or("paged frost requires actual compact source")?;
    let manifest=Manifest::new(binding,surface.radius_m(),surface.face_resolution(),storage)?;
    let h=manifest.header();w.write_all(&h).map_err(io_error)?;
    let mut previous=word64(&h,HEADER_SUM);let mut index=0u64;let mut total_runs=0usize;
    let mut clear_tiles=0u64;let mut total_mixed=0usize;let mut rows=0usize;let mut page=Vec::with_capacity(PAYLOAD);
    for row in surface.compact_clear_run_rows().ok_or("actual paged runs missing")?{
        if page.len()+CLEAR_ROW>PAYLOAD{append_page(&mut w,RUNS,&mut index,&mut previous,rows,&page)?;page.clear();rows=0;}
        page.push(face_id(row.face));page.extend(row.start_morton.to_le_bytes());page.extend(row.end_morton_exclusive.to_le_bytes());
        rows+=1;total_runs+=1;clear_tiles=clear_tiles.checked_add(row.end_morton_exclusive-row.start_morton).ok_or("paged clear tile count overflow")?;
    }
    if rows>0{append_page(&mut w,RUNS,&mut index,&mut previous,rows,&page)?;page.clear();rows=0;}
    let stride=MIXED_KEY+manifest.leaf;
    for (key,values)in surface.compact_mixed_rows().ok_or("actual paged mixed missing")?{
        if values.len()!=manifest.leaf{return Err("actual paged mixed leaf shape changed".into());}
        if page.len()+stride>PAYLOAD{append_page(&mut w,MIXED,&mut index,&mut previous,rows,&page)?;page.clear();rows=0;}
        page.push(face_id(key.face));page.extend(key.x.to_le_bytes());page.extend(key.y.to_le_bytes());page.extend(values);
        rows+=1;total_mixed+=1;
    }
    if rows>0{append_page(&mut w,MIXED,&mut index,&mut previous,rows,&page)?;}
    if total_runs!=storage.clear_runs||total_mixed!=storage.mixed_tiles||clear_tiles!=storage.clear_tiles{
        return Err("actual pinned storage counts changed".into());
    }
    let final_seal=seal(index,storage);
    append_page(&mut w,SEAL,&mut index,&mut previous,0,&final_seal)
}
enum Row<'a>{Clear(ClearRun),Mixed(FrostTileKey,&'a[u8])}
fn read_stream(mut r:impl Read,binding:PagedFrostBinding,radius:f64,resolution:u32,mut on_row:impl FnMut(Row<'_>)->Result<(),String>)
    ->Result<CompactFrostStorage,String>{
    let mut h=[0;HEADER];r.read_exact(&mut h).map_err(io_error)?;
    let manifest=Manifest::parse(&h,binding,radius,resolution)?;
    let expected=manifest.storage;
    let chart=FrostSurface::new_compact(radius,resolution)?;
    let side=u64::from(resolution/chart.tile_edge());let end=side*side;
    let stride=MIXED_KEY+manifest.leaf;
    let(mut index,mut previous)=(0u64,word64(&h,HEADER_SUM));
    let(mut clear,mut mixed,mut clear_tiles)=(0usize,0usize,0u64);
    let mut last_clear=None::<ClearRun>;let mut last_mixed=None::<(FrostFace,u64)>;
    let mut page=Vec::with_capacity(PAYLOAD);
    loop{
        let mut h=[0;PAGE_HEADER];r.read_exact(&mut h).map_err(io_error)?;
        let next=index.checked_add(1).ok_or("paged frost index overflow")?;
        if h[1..4]!=[0;3]||word64(&h,4)!=next||word64(&h,20)!=previous{
            return Err("paged frost gap/duplicate/foreign chain".into());
        }
        let n=word32(&h,12)as usize;let len=word32(&h,16)as usize;let kind=h[0];
        let remaining_clear=expected.clear_runs-clear;let remaining_mixed=expected.mixed_tiles-mixed;
        let (expected_kind,expected_rows,expected_len)=if remaining_clear>0{
            let count=remaining_clear.min(PAYLOAD/CLEAR_ROW);(RUNS,count,count*CLEAR_ROW)
        }else if remaining_mixed>0{
            let count=remaining_mixed.min(PAYLOAD/stride);(MIXED,count,count*stride)
        }else{(SEAL,0,SEAL_LEN)};
        if kind!=expected_kind||n!=expected_rows||len!=expected_len||len>PAYLOAD{
            return Err("noncanonical or oversized paged frost frame/count".into());
        }
        page.resize(len,0);r.read_exact(&mut page).map_err(io_error)?;
        let sum=hash(hash(previous,&h[..PAGE_SUM]),&page);
        if word64(&h,PAGE_SUM)!=sum{return Err("paged frost chain checksum mismatch".into());}
        match kind{
            RUNS=>{
                for raw in page.chunks_exact(CLEAR_ROW){
                    let row=ClearRun{face:face(raw[0])?,start_morton:word64(raw,1),end_morton_exclusive:word64(raw,9)};
                    if row.start_morton>=row.end_morton_exclusive||row.end_morton_exclusive>end
                        ||last_clear.is_some_and(|p|row.face<p.face||row.face==p.face&&row.start_morton<=p.end_morton_exclusive){
                        return Err("invalid or noncanonical paged clear rows".into());
                    }
                    clear_tiles=clear_tiles.checked_add(row.end_morton_exclusive-row.start_morton).ok_or("paged clear tile count overflow")?;
                    if clear_tiles>expected.clear_tiles{return Err("paged clear tile count exceeds manifest".into());}
                    on_row(Row::Clear(row))?;last_clear=Some(row);clear+=1;
                }
            },
            MIXED=>{
                for raw in page.chunks_exact(stride){
                    let key=FrostTileKey{face:face(raw[0])?,x:word32(raw,1),y:word32(raw,5)};
                    let code=chart.compact_morton_key(key).ok_or("foreign paged mixed coordinate")?;
                    let order=(key.face,code);let values=&raw[MIXED_KEY..];
                    if last_mixed.is_some_and(|p|order<=p)||values.iter().all(|&v|v==0)||values.iter().all(|&v|v==FULL_FROST){
                        return Err("noncanonical paged mixed rows/scalars".into());
                    }
                    on_row(Row::Mixed(key,values))?;last_mixed=Some(order);mixed+=1;
                }
            },
            SEAL=>{
                if clear_tiles!=expected.clear_tiles||page.as_slice()!=seal(index,expected).as_slice(){
                    return Err("paged frost incomplete/faulty final seal".into());
                }
                return Ok(expected);
            },
            _=>return Err("unknown paged frost row".into()),
        }
        index=next;previous=sum;
    }
}
/// Detached decode allocates only its eventual sparse canonical store and
/// one bounded frame. Caller validates the outer typed region/wallet/object
/// and receipt frontier before installing the result.
pub fn read_paged_frost(r:impl Read,binding:PagedFrostBinding,radius:f64,resolution:u32)->Result<FrostSurface,String>{
    let mut builder=PagedFrostBuilder::new(radius,resolution)?;
    let expected=read_stream(r,binding,radius,resolution,|row|match row{
        Row::Clear(v)=>builder.append_clear(v),Row::Mixed(k,v)=>builder.append_mixed(k,v.to_vec()),
    })?;
    builder.finish(expected)
}
/// Read back the candidate temp against the same immutable live cut, not
/// a second detached clone of the entire scalar map. Every actual row and
/// final ordered seal must match; a short/extended stream fails closed.
pub fn verify_paged_frost_against(r:impl Read,binding:PagedFrostBinding,surface:&FrostSurface)->Result<(),String>{
    let mut runs=surface.compact_clear_run_rows().ok_or("selected paged runs missing")?;
    let mut mixed=surface.compact_mixed_rows().ok_or("selected paged mixed missing")?;
    let expected=read_stream(r,binding,surface.radius_m(),surface.face_resolution(),|row|{
        let exact=match row{Row::Clear(v)=>runs.next()==Some(v),Row::Mixed(k,v)=>mixed.next().is_some_and(|(key,values)|key==k&&values==v)};
        if exact{Ok(())}else{Err("paged candidate differs from actual pinned ground row".into())}
    })?;
    if surface.compact_storage()!=Some(expected)||runs.next().is_some()||mixed.next().is_some(){
        return Err("paged candidate lost actual canonical rows".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests{
    use super::*;
    use std::io::Cursor;
    fn binding()->PagedFrostBinding{PagedFrostBinding{epoch:7,profile:11,source:19,paid_value_bits:1_f64.to_bits(),paid_correction_bits:0}}
    #[test]
    fn bounded_many_pages_wide_endpoint_and_pinned_cut(){
        let mut b=PagedFrostBuilder::new(6250.,1_048_576).unwrap();
        // 2^32 exclusive endpoint remains wide; many disjoint actual mixed
        // leaves force multiple bounded pages, not an all-world leaf map.
        b.append_clear(ClearRun{face:FrostFace::PosX,start_morton:(1u64<<32)-4,end_morton_exclusive:1u64<<32}).unwrap();
        for code in 0..2048u32{
            // Canonical Morton sequence, not lexicographic x/y.
            let (mut x,mut y)=(0u32,0u32);
            for bit in 0..16{x|=((code>>(2*bit))&1)<<bit;y|=((code>>(2*bit+1))&1)<<bit;}
            let mut row=vec![FULL_FROST;256];row[0]=(code%254)as u8+1;
            b.append_mixed(FrostTileKey{face:FrostFace::NegX,x,y},row).unwrap();
        }
        let counts=b.storage();let mut source=b.finish(counts).unwrap();
        let cut=source.pin_compact_cut().unwrap();
        let key=FrostTileKey{face:FrostFace::NegX,x:0,y:0};
        // Actual mutation of the original scalar after pin must not alter
        // the independently sealed cut. A clear-run mutation remains shared
        // up to its own write as well.
        let old=cut.tile_state(key).unwrap().unwrap().clone();
        source.tiles.mixed_or_insert(key,256).unwrap()[0]=0;
        source.tiles.insert_clear(FrostTileKey{face:FrostFace::PosY,x:5,y:5}).unwrap();
        assert_eq!(cut.tile_state(key).unwrap().unwrap(),&old);
        assert!(cut.tile_state(FrostTileKey{face:FrostFace::PosY,x:5,y:5}).unwrap().is_none());
        assert_ne!(source.tile_state(key).unwrap(),cut.tile_state(key).unwrap());
        let mut bytes=Vec::new();write_paged_frost(&mut bytes,&cut,binding()).unwrap();
        assert!(bytes.len()>MAX_PAGED_FROST_FRAME_BYTES*2);
        verify_paged_frost_against(Cursor::new(&bytes),binding(),&cut).unwrap();
        assert!(verify_paged_frost_against(Cursor::new(&bytes),binding(),&source).is_err());
        let restored=read_paged_frost(Cursor::new(&bytes),binding(),6250.,1_048_576).unwrap();
        assert_eq!(restored.compact_storage(),cut.compact_storage());
        cut.validate_compact_successor(&restored).unwrap();restored.validate_compact_successor(&cut).unwrap();
        restored.validate_compact_successor(&source).unwrap();
        assert!(source.validate_compact_successor(&restored).is_err());
        for bad in [HEADER,bytes.len()-1]{
            assert!(read_paged_frost(Cursor::new(&bytes[..bad]),binding(),6250.,1_048_576).is_err());
        }
        let mut corrupt=bytes.clone();corrupt[HEADER+PAGE_HEADER+2]^=1;
        assert!(read_paged_frost(Cursor::new(corrupt),binding(),6250.,1_048_576).is_err());
        let mut wrong=binding();wrong.source+=1;
        assert!(read_paged_frost(Cursor::new(bytes),wrong,6250.,1_048_576).is_err());
    }
    #[test]
    fn no_op_replica_replay_preserves_exact_paged_bytes_and_pinned_cut(){
        use super::super::{FrostTileSnapshot,FrostTileState};
        let mut builder=PagedFrostBuilder::new(6250.,1_048_576).unwrap();
        builder.append_clear(ClearRun{face:FrostFace::PosX,start_morton:(1u64<<32)-4,end_morton_exclusive:1u64<<32}).unwrap();
        let key=FrostTileKey{face:FrostFace::NegX,x:0,y:0};
        let mut values=vec![FULL_FROST;256];values[128]=100;
        builder.append_mixed(key,values.clone()).unwrap();
        let counts=builder.storage();let mut live=builder.finish(counts).unwrap();
        let pinned=live.pin_compact_cut().unwrap();
        let mut before=Vec::new();write_paged_frost(&mut before,&pinned,binding()).unwrap();
        for value in [100,101,200]{
            values[128]=value;
            live.tiles.merge_validated_tile(&FrostTileSnapshot{key,state:FrostTileState::Mixed(values.clone())});
        }
        let mut replayed=Vec::new();write_paged_frost(&mut replayed,&live,binding()).unwrap();
        assert_eq!(before,replayed);
        verify_paged_frost_against(Cursor::new(&replayed),binding(),&pinned).unwrap();
        values[128]=99;
        live.tiles.merge_validated_tile(&FrostTileSnapshot{key,state:FrostTileState::Mixed(values)});
        let mut changed=Vec::new();write_paged_frost(&mut changed,&live,binding()).unwrap();
        assert_ne!(before,changed);
        verify_paged_frost_against(Cursor::new(&before),binding(),&pinned).unwrap();
        assert!(verify_paged_frost_against(Cursor::new(&before),binding(),&live).is_err());
        let restored=read_paged_frost(Cursor::new(changed),binding(),6250.,1_048_576).unwrap();
        live.validate_compact_successor(&restored).unwrap();restored.validate_compact_successor(&live).unwrap();
    }

    #[test]
    fn rejected_append_can_never_be_finished(){
        let mut b=PagedFrostBuilder::new(1000.,131_072).unwrap();
        let row=ClearRun{face:FrostFace::PosX,start_morton:0,end_morton_exclusive:1};
        b.append_clear(row).unwrap();
        assert!(b.append_clear(row).is_err());let counts=b.storage();assert!(b.finish(counts).is_err());
        let mut b=PagedFrostBuilder::new(1000.,131_072).unwrap();b.append_clear(row).unwrap();
        let mut v=vec![FULL_FROST;256];v[0]=0;
        assert!(b.append_mixed(FrostTileKey{face:FrostFace::PosX,x:0,y:0},v).is_err());
    }
}
