//! Selected E249 paged cut transport, independent of all historical V1/V12/V19
//! bytes. One authenticated SessionBinding plus a one-page ACK window. The
//! checksum/chain detects ordering/corruption; it is NOT a network MAC. The
//! actual selected transport must authenticate the endpoint before calling.
use crate::replica::{CompactPaidArea,CompactReplicaMeta,FrostHost,PeerFrontier,ReplicaError,WorldIdentity,COMPACT_REPLICA_VERSION};
use crate::thaw::{ClearRun,CompactFrostStorage,FrostFace,FrostSurface,FrostTileKey,PagedFrostBuilder};
use crate::transport::SessionBinding;
use std::fmt;

pub const PAGED_FRAME_MAX:usize=256*1024;
const MAGIC:[u8;8]=*b"FRPAGE01";
const HEADER:usize=112;
const BODY_MAX:usize=PAGED_FRAME_MAX-HEADER;
const MAX_PEERS:usize=64; // existing actual authenticated peer frontier capacity
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
#[repr(u8)]
pub enum PagedLane{Frost=1,Object=2,Story=3}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
#[repr(u8)]
pub enum PagedKind{Manifest=1,Data=2,Seal=3,Ack=4}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct PagedTransfer{pub binding:SessionBinding,pub transfer_id:u64,pub base_sequence:u64,pub source_sequence:u64,pub lane:PagedLane}
impl PagedTransfer{
    pub fn new(binding:SessionBinding,transfer_id:u64,base_sequence:u64,source_sequence:u64,lane:PagedLane)->Result<Self,PagedError>{
        SessionBinding::new(binding.world,binding.peer,binding.session).map_err(|_|PagedError::Foreign)?;
        if transfer_id==0||source_sequence<base_sequence{return Err(PagedError::Frontier);}
        Ok(Self{binding,transfer_id,base_sequence,source_sequence,lane})
    }
}
#[derive(Clone,Debug,Eq,PartialEq)]
pub enum PagedError{Foreign,Frontier,Order,Malformed,Overflow,State,Canonical(String)}
impl fmt::Display for PagedError{fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result{write!(f,"{self:?}")}}
impl std::error::Error for PagedError{}
fn canon(e:impl ToString)->PagedError{PagedError::Canonical(e.to_string())}
fn canon_replica(e:ReplicaError)->PagedError{PagedError::Canonical(format!("{e:?}"))}
#[derive(Clone,Copy,Debug,Default,Eq,PartialEq)]
pub struct PagedDigest([u64;2]);
impl PagedDigest{
    fn of(parts:impl IntoIterator<Item=impl AsRef<[u8]>>)->Self{
        let mut h=[0xcbf2_9ce4_8422_2325,0x8422_2325_cbf2_9ce4];
        for part in parts{for &b in part.as_ref(){h[0]=(h[0]^u64::from(b)).wrapping_mul(0x100000001b3);h[1]=(h[1]^u64::from(b).rotate_left(17)).wrapping_mul(0x9e3779b185ebca87);}}
        Self(h)
    }
    fn put(self,out:&mut Vec<u8>){u64_put(out,self.0[0]);u64_put(out,self.0[1]);}
    pub fn words(self)->[u64;2]{self.0}
}
fn u64_put(out:&mut Vec<u8>,n:u64){out.extend(n.to_le_bytes());}
fn u32_put(out:&mut Vec<u8>,n:u32){out.extend(n.to_le_bytes());}
fn read_u64(b:&[u8],i:usize)->u64{u64::from_le_bytes(b[i..i+8].try_into().expect("preflight fixed length"))}
fn read_u32(b:&[u8],i:usize)->u32{u32::from_le_bytes(b[i..i+4].try_into().expect("preflight fixed length"))}
fn read_digest(b:&[u8],i:usize)->PagedDigest{PagedDigest([read_u64(b,i),read_u64(b,i+8)])}
#[derive(Clone,Copy)]
pub struct PagedFrame<'a>{pub transfer:PagedTransfer,pub kind:PagedKind,pub index:u64,pub previous:PagedDigest,pub digest:PagedDigest,pub body:&'a[u8],_parsed:()}
impl<'a> PagedFrame<'a>{
    pub fn parse(b:&'a[u8])->Result<Self,PagedError>{
        if b.len()<HEADER||b.len()>PAGED_FRAME_MAX||b[..8]!=MAGIC||b[10..12]!=[0;2]||HEADER+read_u32(b,92)as usize!=b.len(){return Err(PagedError::Malformed);}
        let kind=match b[8]{1=>PagedKind::Manifest,2=>PagedKind::Data,3=>PagedKind::Seal,4=>PagedKind::Ack,_=>return Err(PagedError::Malformed)};
        let lane=match b[9]{1=>PagedLane::Frost,2=>PagedLane::Object,3=>PagedLane::Story,_=>return Err(PagedError::Malformed)};
        let binding=SessionBinding::new(WorldIdentity{epoch:read_u64(b,12),profile:read_u64(b,20)},read_u64(b,28),read_u64(b,36)).map_err(|_|PagedError::Foreign)?;
        let transfer=PagedTransfer::new(binding,read_u64(b,44),read_u64(b,52),read_u64(b,60),lane)?;
        let previous=read_digest(b,76);let digest=read_digest(b,96);
        if digest!=PagedDigest::of([&b[..96],&b[HEADER..]]){return Err(PagedError::Malformed);}
        Ok(Self{transfer,kind,index:read_u64(b,68),previous,digest,body:&b[HEADER..],_parsed:()})
    }
}
/// Immutable parse witness for the already validated socket page. Unlike
/// PagedFrame's public fields, this envelope cannot be rebuilt from a caller's
/// altered header/body. Read-only access is enough to dispatch by exact lane,
/// binding and frontier without rehashing a full page.
pub(crate) struct VerifiedPagedFrame<'a>(PagedFrame<'a>);
impl<'a> VerifiedPagedFrame<'a>{
    pub(crate) fn parse(bytes:&'a[u8])->Result<Self,PagedError>{PagedFrame::parse(bytes).map(Self)}
}
impl<'a> std::ops::Deref for VerifiedPagedFrame<'a>{
    type Target=PagedFrame<'a>;
    fn deref(&self)->&Self::Target{&self.0}
}
pub fn is_paged_frame(b:&[u8])->bool{b.starts_with(&MAGIC)}
fn encode(transfer:PagedTransfer,kind:PagedKind,index:u64,previous:PagedDigest,body:&[u8])->Result<Vec<u8>,PagedError>{
    if body.len()>BODY_MAX{return Err(PagedError::Malformed);}
    let mut out=Vec::with_capacity(HEADER+body.len());out.extend(MAGIC);out.extend([kind as u8,transfer.lane as u8,0,0]);
    for value in [transfer.binding.world.epoch,transfer.binding.world.profile,transfer.binding.peer,transfer.binding.session,transfer.transfer_id,transfer.base_sequence,transfer.source_sequence,index]{u64_put(&mut out,value);}
    previous.put(&mut out);u32_put(&mut out,body.len() as u32);
    let digest=PagedDigest::of([out.as_slice(),body]);digest.put(&mut out);out.extend(body);Ok(out)
}
/// One outstanding ordered frame, retained until the exact authenticated
/// ACK. Dropped ACK -> same bytes, duplicate ACK -> no extra advance.
struct PendingPage{wire:Vec<u8>,kind:PagedKind,digest:PagedDigest}
pub struct PageSender{transfer:PagedTransfer,next:u64,chain:PagedDigest,pending:Option<PendingPage>,last_ack:Option<(u64,PagedDigest)>,sealed:bool}
impl PageSender{
    pub fn new(transfer:PagedTransfer)->Self{Self{transfer,next:0,chain:Default::default(),pending:None,last_ack:None,sealed:false}}
    pub fn transfer(&self)->PagedTransfer{self.transfer}
    pub fn frame(&self)->Option<&[u8]>{self.pending.as_ref().map(|p|p.wire.as_slice())}
    pub fn next_index(&self)->u64{self.next}
    pub fn chain(&self)->PagedDigest{self.chain}
    pub fn sealed(&self)->bool{self.sealed}
    pub fn offer(&mut self,kind:PagedKind,body:&[u8])->Result<(),PagedError>{
        if self.pending.is_some()||self.sealed||kind==PagedKind::Ack||(self.next==0)!=(kind==PagedKind::Manifest){return Err(PagedError::State);}
        let wire=encode(self.transfer,kind,self.next,self.chain,body)?;
        // This is the just-produced immutable wire, not external input. The
        // encoder computed its digest already; keep that exact ACK witness.
        let digest=read_digest(&wire,96);
        self.pending=Some(PendingPage{wire,kind,digest});Ok(())
    }
    pub fn acknowledge(&mut self,bytes:&[u8])->Result<bool,PagedError>{
        let ack=PagedFrame::parse(bytes)?;if ack.transfer!=self.transfer||ack.kind!=PagedKind::Ack||!ack.body.is_empty(){return Err(PagedError::Foreign);}
        if self.last_ack==Some((ack.index,ack.previous)){return Ok(false);}
        let sent=self.pending.as_ref().ok_or(PagedError::State)?;
        if ack.index!=self.next||ack.previous!=sent.digest{return Err(PagedError::Order);}
        self.next=self.next.checked_add(1).ok_or(PagedError::Overflow)?;
        self.chain=sent.digest;self.sealed=sent.kind==PagedKind::Seal;self.last_ack=Some((ack.index,ack.previous));self.pending=None;Ok(true)
    }
}
/// Detached receiver's ordering/chain gate. Validate and append actual
/// canonical rows BEFORE committing the frame. An invalid receiver is
/// poisoned, never used to publish a partially installed world.
pub struct PageReceiver{transfer:PagedTransfer,next:u64,chain:PagedDigest,last:Option<(u64,PagedDigest)>,sealed:bool}
impl PageReceiver{
    pub fn new(transfer:PagedTransfer)->Self{Self{transfer,next:0,chain:Default::default(),last:None,sealed:false}}
    pub fn transfer(&self)->PagedTransfer{self.transfer}
    pub fn chain(&self)->PagedDigest{self.chain}
    pub fn inspect(&self,frame:&PagedFrame<'_>)->Result<bool,PagedError>{
        if frame.transfer!=self.transfer||frame.kind==PagedKind::Ack{return Err(PagedError::Foreign);}
        if self.last==Some((frame.index,frame.digest)){return Ok(false);}
        if self.sealed||frame.index!=self.next||frame.previous!=self.chain||(self.next==0)!=(frame.kind==PagedKind::Manifest){return Err(PagedError::Order);}
        Ok(true)
    }
    pub fn commit(&mut self,frame:&PagedFrame<'_>)->Result<Vec<u8>,PagedError>{
        if self.inspect(frame)?{self.next=self.next.checked_add(1).ok_or(PagedError::Overflow)?;self.chain=frame.digest;self.last=Some((frame.index,frame.digest));self.sealed=frame.kind==PagedKind::Seal;}
        encode(self.transfer,PagedKind::Ack,frame.index,frame.digest,&[])
    }
}
#[derive(Clone,Copy,Debug,Default,Eq,PartialEq)]
struct Counts{runs:u64,clear:u64,mixed:u64,bytes:u64}
impl Counts{
    fn storage(s:CompactFrostStorage)->Self{Self{runs:s.clear_runs as u64,clear:s.clear_tiles,mixed:s.mixed_tiles as u64,bytes:s.mixed_bytes as u64}}
    fn exact(self)->Result<CompactFrostStorage,PagedError>{Ok(CompactFrostStorage{clear_runs:usize::try_from(self.runs).map_err(|_|PagedError::Overflow)?,clear_tiles:self.clear,mixed_tiles:usize::try_from(self.mixed).map_err(|_|PagedError::Overflow)?,mixed_bytes:usize::try_from(self.bytes).map_err(|_|PagedError::Overflow)?})}
    fn put(self,out:&mut Vec<u8>){for n in [self.runs,self.clear,self.mixed,self.bytes]{u64_put(out,n);}}
    fn get(b:&[u8],at:usize)->Self{Self{runs:read_u64(b,at),clear:read_u64(b,at+8),mixed:read_u64(b,at+16),bytes:read_u64(b,at+24)}}
    fn within(self,other:Self)->bool{self.runs<=other.runs&&self.clear<=other.clear&&self.mixed<=other.mixed&&self.bytes<=other.bytes}
    fn add_run(&mut self,r:ClearRun)->Result<(),PagedError>{self.runs=self.runs.checked_add(1).ok_or(PagedError::Overflow)?;self.clear=self.clear.checked_add(r.end_morton_exclusive.checked_sub(r.start_morton).ok_or(PagedError::Malformed)?).ok_or(PagedError::Overflow)?;Ok(())}
    fn add_mixed(&mut self,len:usize)->Result<(),PagedError>{self.mixed=self.mixed.checked_add(1).ok_or(PagedError::Overflow)?;self.bytes=self.bytes.checked_add(len as u64).ok_or(PagedError::Overflow)?;Ok(())}
}
fn face_byte(f:FrostFace)->u8{match f{FrostFace::PosX=>0,FrostFace::NegX=>1,FrostFace::PosY=>2,FrostFace::NegY=>3,FrostFace::PosZ=>4,FrostFace::NegZ=>5}}
fn face(v:u8)->Result<FrostFace,PagedError>{Ok(match v{0=>FrostFace::PosX,1=>FrostFace::NegX,2=>FrostFace::PosY,3=>FrostFace::NegY,4=>FrostFace::PosZ,5=>FrostFace::NegZ,_=>return Err(PagedError::Malformed)})}
fn manifest(meta:&CompactReplicaMeta,s:&FrostSurface,counts:Counts)->Vec<u8>{
    let mut b=Vec::new();u64_put(&mut b,s.radius_m().to_bits());u32_put(&mut b,s.face_resolution());u32_put(&mut b,s.tile_edge());counts.put(&mut b);
    u64_put(&mut b,meta.area.value().to_bits());u64_put(&mut b,meta.area.correction().to_bits());u32_put(&mut b,meta.peers.len() as u32);
    for p in &meta.peers{for n in [p.peer,p.session,p.sequence]{u64_put(&mut b,n);}}b
}
fn read_manifest(t:PagedTransfer,b:&[u8],radius:f64,resolution:u32)->Result<(CompactReplicaMeta,Counts,PagedFrostBuilder),PagedError>{
    if b.len()<68||read_u64(b,0)!=radius.to_bits()||read_u32(b,8)!=resolution{return Err(PagedError::Foreign);}
    let edge=read_u32(b,12);if edge!=resolution.min(16)||edge==0||resolution%edge!=0{return Err(PagedError::Malformed);}
    let count=Counts::get(b,16);let side=u64::from(resolution/edge);let max_tiles=side.checked_mul(side).and_then(|n|n.checked_mul(6)).ok_or(PagedError::Overflow)?;
    if count.clear.checked_add(count.mixed).is_none_or(|n|n>max_tiles)||count.runs>count.clear||count.bytes!=count.mixed.checked_mul(u64::from(edge)*u64::from(edge)).ok_or(PagedError::Overflow)?{return Err(PagedError::Malformed);}
    count.exact()?;
    let area=CompactPaidArea::from_parts(f64::from_bits(read_u64(b,48)),f64::from_bits(read_u64(b,56))).map_err(canon)?;
    if area.correction().to_bits()!=read_u64(b,56){return Err(PagedError::Malformed);}
    let n=read_u32(b,64) as usize;if n>MAX_PEERS||b.len()!=68+24*n{return Err(PagedError::Malformed);}
    let mut peers=Vec::with_capacity(n);let(mut last,mut sum)=(0u64,0u64);
    for i in 0..n{let at=68+i*24;let p=PeerFrontier{peer:read_u64(b,at),session:read_u64(b,at+8),sequence:read_u64(b,at+16)};
        if p.peer<=last||p.session==0||p.sequence>t.source_sequence{return Err(PagedError::Frontier);}
        last=p.peer;sum=sum.checked_add(p.sequence).ok_or(PagedError::Overflow)?;peers.push(p);}
    if sum>t.source_sequence{return Err(PagedError::Frontier);}
    let meta=CompactReplicaMeta{version:COMPACT_REPLICA_VERSION,world:t.binding.world,sequence:t.source_sequence,area,peers};
    Ok((meta,count,PagedFrostBuilder::new(radius,resolution).map_err(canon)?))
}
/// The exact actual pinned Frost cut and canonical metadata remain associated
/// until the caller explicitly takes the completed cut. An unrelated surface
/// cannot manufacture this proof from a claimed area or scalar count.
pub struct PagedReplicaCompleted{meta:CompactReplicaMeta,surface:FrostSurface,seal:PagedFrostSeal}
impl PagedReplicaCompleted{
    pub fn meta(&self)->&CompactReplicaMeta{&self.meta} pub fn surface(&self)->&FrostSurface{&self.surface} pub fn seal(&self)->&PagedFrostSeal{&self.seal}
    pub fn into_parts(self)->(CompactReplicaMeta,FrostSurface,PagedFrostSeal){(self.meta,self.surface,self.seal)}
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct PagedFrostSeal{transfer:PagedTransfer,digest:PagedDigest,radius_bits:u64,resolution:u32}
impl PagedFrostSeal{pub fn transfer(&self)->PagedTransfer{self.transfer}pub fn digest(&self)->PagedDigest{self.digest}pub fn radius_bits(&self)->u64{self.radius_bits}pub fn resolution(&self)->u32{self.resolution}}
pub struct PagedReplicaSender{pages:PageSender,meta:CompactReplicaMeta,cut:FrostSurface,expected:Counts,emitted:Counts,clear_after:Option<(FrostFace,u64)>,mixed_after:Option<(FrostFace,u64)>,mixed_phase:bool}
impl PagedReplicaSender{
    pub fn new(binding:SessionBinding,transfer_id:u64,base_sequence:u64,host:&FrostHost)->Result<Self,PagedError>{
        let meta=host.compact_metadata().map_err(canon_replica)?;
        if meta.world!=binding.world{return Err(PagedError::Foreign);}
        let transfer=PagedTransfer::new(binding,transfer_id,base_sequence,meta.sequence,PagedLane::Frost)?;
        let cut=host.surface().pin_compact_cut().map_err(canon)?;meta.validate(&cut,binding.world).map_err(canon_replica)?;
        let expected=Counts::storage(cut.compact_storage().ok_or(PagedError::Foreign)?);
        Ok(Self{pages:PageSender::new(transfer),meta,cut,expected,emitted:Default::default(),clear_after:None,mixed_after:None,mixed_phase:false})
    }
    pub fn transfer(&self)->PagedTransfer{self.pages.transfer()}
    pub fn cut(&self)->&FrostSurface{&self.cut} pub fn meta(&self)->&CompactReplicaMeta{&self.meta}
    pub fn seal(&self)->Option<PagedFrostSeal>{self.pages.sealed().then(||PagedFrostSeal{transfer:self.transfer(),digest:self.pages.chain(),radius_bits:self.cut.radius_m().to_bits(),resolution:self.cut.face_resolution()})}
    pub fn acknowledge(&mut self,bytes:&[u8])->Result<bool,PagedError>{self.pages.acknowledge(bytes)}
    pub fn frame(&mut self)->Result<Option<&[u8]>,PagedError>{
        if self.pages.frame().is_none()&&!self.pages.sealed(){
            if self.pages.next_index()==0{self.pages.offer(PagedKind::Manifest,&manifest(&self.meta,&self.cut,self.expected))?;}
            else if self.emitted==self.expected{
                let mut seal=Vec::new();self.emitted.put(&mut seal);self.pages.chain().put(&mut seal);self.pages.offer(PagedKind::Seal,&seal)?;
            }else{
                let mut body=Vec::with_capacity(BODY_MAX);
                if !self.mixed_phase{
                    let mut rows=self.cut.compact_clear_run_rows_from(self.clear_after).ok_or(PagedError::Foreign)?;
                    while let Some(r)=rows.next(){
                        if body.len()+18>BODY_MAX{break;}
                        body.extend([0,face_byte(r.face)]);u64_put(&mut body,r.start_morton);u64_put(&mut body,r.end_morton_exclusive);
                        self.emitted.add_run(r)?;self.clear_after=Some((r.face,r.start_morton));
                    }
                    self.mixed_phase=self.emitted.runs==self.expected.runs;
                }
                if self.mixed_phase{
                    for (key,values) in self.cut.compact_mixed_rows_from(self.mixed_after).ok_or(PagedError::Foreign)?{
                        if body.len()+14+values.len()>BODY_MAX{break;}
                        body.extend([1,face_byte(key.face)]);u32_put(&mut body,key.x);u32_put(&mut body,key.y);u32_put(&mut body,values.len() as u32);body.extend(values);
                        self.emitted.add_mixed(values.len())?;self.mixed_after=Some((key.face,self.cut.compact_morton_key(key).ok_or(PagedError::Malformed)?));
                    }
                }
                if body.is_empty()||!self.emitted.within(self.expected){return Err(PagedError::State);}
                self.pages.offer(PagedKind::Data,&body)?;
            }
        }Ok(self.pages.frame())
    }
}
/// Rejoin/initial snapshot receiver: exact world, session, geometry and old
/// frontier are provided from actual negotiated authority. No global memory
/// limit substitutes for the physical shape; no allocation from claimed counts.
pub struct PagedReplicaReceiver{binding:SessionBinding,transfer_id:u64,base:u64,radius:f64,resolution:u32,pages:Option<PageReceiver>,meta:Option<CompactReplicaMeta>,expected:Counts,seen:Counts,builder:Option<PagedFrostBuilder>,mixed_phase:bool,completed:Option<PagedReplicaCompleted>,failed:bool}
impl PagedReplicaReceiver{
    pub fn new(binding:SessionBinding,transfer_id:u64,base_sequence:u64,radius:f64,resolution:u32)->Result<Self,PagedError>{
        PagedTransfer::new(binding,transfer_id,base_sequence,base_sequence,PagedLane::Frost)?;
        Ok(Self{binding,transfer_id,base:base_sequence,radius,resolution,pages:None,meta:None,expected:Default::default(),seen:Default::default(),builder:None,mixed_phase:false,completed:None,failed:false})
    }
    pub fn accept(&mut self,bytes:&[u8])->Result<Vec<u8>,PagedError>{
        if self.failed{return Err(PagedError::State);}
        let f=VerifiedPagedFrame::parse(bytes)?;
        self.accept_verified(f)
    }
    pub(crate) fn accept_verified(&mut self,f:VerifiedPagedFrame<'_>)->Result<Vec<u8>,PagedError>{
        if self.failed{return Err(PagedError::State);}
        // Network corruption, a stale transfer or a gap cannot mutate the
        // detached builder. The exact outstanding frame may be retransmitted.
        if f.transfer.binding!=self.binding||f.transfer.transfer_id!=self.transfer_id||f.transfer.base_sequence!=self.base||f.transfer.lane!=PagedLane::Frost{return Err(PagedError::Foreign);}
        if let Some(pages)=self.pages.as_ref(){pages.inspect(&f)?;}
        else if f.kind!=PagedKind::Manifest||f.index!=0||f.previous!=PagedDigest::default(){return Err(PagedError::Order);}
        let result=self.accept_inner(&f);if result.is_err(){self.failed=true;self.builder=None;self.completed=None;}result
    }
    fn accept_inner(&mut self,f:&PagedFrame<'_>)->Result<Vec<u8>,PagedError>{
        if self.pages.is_none(){self.pages=Some(PageReceiver::new(f.transfer));}
        let pages=self.pages.as_mut().expect("receiver initialized");
        if !pages.inspect(f)?{return pages.commit(f);}
        match f.kind{
            PagedKind::Manifest=>{let(meta,count,builder)=read_manifest(f.transfer,f.body,self.radius,self.resolution)?;self.meta=Some(meta);self.expected=count;self.builder=Some(builder);}
            PagedKind::Data=>{
                if f.body.is_empty(){return Err(PagedError::Malformed);}let mut body=f.body;
                let builder=self.builder.as_mut().ok_or(PagedError::State)?;
                while !body.is_empty(){
                    if body.len()<2{return Err(PagedError::Malformed);}let direction=face(body[1])?;
                    match body[0]{
                        0 if !self.mixed_phase&&body.len()>=18=>{let r=ClearRun{face:direction,start_morton:read_u64(body,2),end_morton_exclusive:read_u64(body,10)};
                            self.seen.add_run(r)?;if !self.seen.within(self.expected){return Err(PagedError::Malformed);}builder.append_clear(r).map_err(canon)?;body=&body[18..];}
                        1 if body.len()>=14=>{self.mixed_phase=true;if self.seen.runs!=self.expected.runs{return Err(PagedError::Order);}
                            let key=FrostTileKey{face:direction,x:read_u32(body,2),y:read_u32(body,6)};let len=read_u32(body,10)as usize;
                            if len!=self.resolution.min(16)as usize*self.resolution.min(16)as usize||body.len()<14+len{return Err(PagedError::Malformed);}
                            self.seen.add_mixed(len)?;if !self.seen.within(self.expected){return Err(PagedError::Malformed);}builder.append_mixed(key,body[14..14+len].to_vec()).map_err(canon)?;body=&body[14+len..];}
                        _=>return Err(PagedError::Malformed),
                    }
                }
            }
            PagedKind::Seal=>{
                if f.body.len()!=48||Counts::get(f.body,0)!=self.expected||self.seen!=self.expected||read_digest(f.body,32)!=f.previous{return Err(PagedError::Malformed);}
                let meta=self.meta.take().ok_or(PagedError::State)?;let surface=self.builder.take().ok_or(PagedError::State)?.finish(self.expected.exact()?).map_err(canon)?;
                meta.validate(&surface,self.binding.world).map_err(canon_replica)?;
                self.completed=Some(PagedReplicaCompleted{meta,surface,seal:PagedFrostSeal{transfer:f.transfer,digest:f.digest,radius_bits:self.radius.to_bits(),resolution:self.resolution}});
            }
            PagedKind::Ack=>return Err(PagedError::Foreign),
        }
        pages.commit(f)
    }
    pub fn take_completed(&mut self)->Option<PagedReplicaCompleted>{self.completed.take()}
}
#[cfg(test)]
mod tests{
    use super::*;
    fn binding()->SessionBinding{SessionBinding::new(WorldIdentity{epoch:1,profile:7},1,1).unwrap()}
    #[test]fn chain_is_one_window_bound_to_exact_transfer(){
        let t=PagedTransfer::new(binding(),1,4,8,PagedLane::Frost).unwrap();let mut s=PageSender::new(t);let mut r=PageReceiver::new(t);
        s.offer(PagedKind::Manifest,b"one").unwrap();let raw=s.frame().unwrap().to_vec();let f=PagedFrame::parse(&raw).unwrap();let ack=r.commit(&f).unwrap();
        assert_eq!(ack,r.commit(&f).unwrap());assert_eq!(s.frame().unwrap(),raw);assert!(s.acknowledge(&ack).unwrap());assert!(!s.acknowledge(&ack).unwrap());
        s.offer(PagedKind::Seal,b"end").unwrap();let mut bad=s.frame().unwrap().to_vec();bad[HEADER]^=1;assert!(PagedFrame::parse(&bad).is_err());
        let seal=s.frame().unwrap().to_vec();let ack=r.commit(&PagedFrame::parse(&seal).unwrap()).unwrap();assert!(s.acknowledge(&ack).unwrap());assert!(s.sealed());
    }
    #[test]fn verified_route_keeps_exact_acks_and_rejects_bad_order_foreign_or_corrupted_frames(){
        let b=binding();
        let host=FrostHost::new_compact(b.world,FrostSurface::new_compact(20.,32).unwrap()).unwrap();
        let mut sender=PagedReplicaSender::new(b,2,0,&host).unwrap();
        let mut raw_receiver=PagedReplicaReceiver::new(b,2,0,20.,32).unwrap();
        let mut verified_receiver=PagedReplicaReceiver::new(b,2,0,20.,32).unwrap();
        while let Some(wire)=sender.frame().unwrap(){
            let bytes=wire.to_vec();
            let verified=VerifiedPagedFrame::parse(&bytes).unwrap();
            let mut corrupted=bytes.clone();corrupted[96]^=1;
            assert!(VerifiedPagedFrame::parse(&corrupted).is_err());
            assert!(raw_receiver.accept(&corrupted).is_err());
            let wrong_transfer=PagedTransfer::new(b,3,verified.transfer.base_sequence,verified.transfer.source_sequence,PagedLane::Frost).unwrap();
            let foreign=encode(wrong_transfer,verified.kind,verified.index,verified.previous,verified.body).unwrap();
            assert_eq!(verified_receiver.accept_verified(VerifiedPagedFrame::parse(&foreign).unwrap()),Err(PagedError::Foreign));
            let out_of_order=encode(verified.transfer,verified.kind,verified.index+1,verified.previous,verified.body).unwrap();
            assert_eq!(verified_receiver.accept_verified(VerifiedPagedFrame::parse(&out_of_order).unwrap()),Err(PagedError::Order));
            let false_ack=encode(verified.transfer,PagedKind::Ack,verified.index+1,verified.digest,&[]).unwrap();
            assert_eq!(sender.acknowledge(&false_ack),Err(PagedError::Order));
            assert_eq!(sender.frame().unwrap(),Some(bytes.as_slice()));
            let correct_ack=raw_receiver.accept(&bytes).unwrap();
            assert_eq!(verified_receiver.accept_verified(verified).unwrap(),correct_ack);
            assert_eq!(verified_receiver.accept_verified(VerifiedPagedFrame::parse(&bytes).unwrap()).unwrap(),correct_ack);
            assert!(sender.acknowledge(&correct_ack).unwrap());
            assert!(!sender.acknowledge(&correct_ack).unwrap());
        }
        let raw=raw_receiver.take_completed().unwrap();
        let verified=verified_receiver.take_completed().unwrap();
        assert_eq!(verified.seal(),raw.seal());
        assert_eq!(verified.surface().compact_storage(),raw.surface().compact_storage());
        assert_eq!(verified.seal(),&sender.seal().unwrap());
    }
    #[test]fn fragmented_actual_mask_spans_multiple_bounded_pages_and_rejoins_without_truncation(){
        let b=binding();let shape=FrostSurface::new_compact(20.,1024).unwrap();let mut keys=Vec::new();
        for y in 0..64{for x in 0..64{keys.push(FrostTileKey{face:FrostFace::PosX,x,y});}}
        keys.sort_by_key(|k|shape.compact_morton_key(*k).unwrap());let mut builder=PagedFrostBuilder::new(20.,1024).unwrap();
        for key in keys.into_iter().take(1100){let mut values=vec![255;256];values[4]=254;builder.append_mixed(key,values).unwrap();}
        let surface=builder.finish(CompactFrostStorage{clear_runs:0,clear_tiles:0,mixed_tiles:1100,mixed_bytes:1100*256}).unwrap();
        // Detached exact checkpoint fixture (not a fabricated new receipt).
        let area=CompactPaidArea::from_parts(surface.thawed_area_m2(),0.).unwrap();
        let meta=CompactReplicaMeta{version:COMPACT_REPLICA_VERSION,world:b.world,sequence:8,area,peers:Vec::new()};
        let host=FrostHost::restore_compact(meta,surface,b.world).unwrap();let mut sender=PagedReplicaSender::new(b,2,4,&host).unwrap();
        let mut receiver=PagedReplicaReceiver::new(b,2,4,20.,1024).unwrap();let mut data=0;
        while let Some(frame)=sender.frame().unwrap(){let bytes=frame.to_vec();let f=PagedFrame::parse(&bytes).unwrap();assert!(bytes.len()<=PAGED_FRAME_MAX);if f.kind==PagedKind::Data{data+=1;}
            let ack=receiver.accept(&bytes).unwrap();assert_eq!(receiver.accept(&bytes).unwrap(),ack);assert!(sender.acknowledge(&ack).unwrap());}
        assert!(data>1);let completed=receiver.take_completed().unwrap();assert_eq!(completed.meta().sequence,8);
        assert_eq!(completed.surface().compact_storage(),host.surface().compact_storage());assert!(host.surface().compact_mixed_rows().unwrap().eq(completed.surface().compact_mixed_rows().unwrap()));
    }
    #[test]fn actual_cut_roundtrip_and_changed_live_source_is_not_the_pin(){
        use crate::replica::{AuthorizedThaw,CommandId};use bevy::math::DVec3;
        let b=binding();let mut h=FrostHost::new_compact(b.world,FrostSurface::new_compact(20.,32).unwrap()).unwrap();h.authorize_session(1,1).unwrap();
        let run=|seq|AuthorizedThaw{world:b.world,id:CommandId{peer:1,session:1,sequence:seq},center:DVec3::X,radius_m:1.55,budget_m2:0.03};
        h.apply(run(1)).unwrap();let mut s=PagedReplicaSender::new(b,7,0,&h).unwrap();h.apply(run(2)).unwrap();
        let mut r=PagedReplicaReceiver::new(b,7,0,20.,32).unwrap();while let Some(frame)=s.frame().unwrap(){let bytes=frame.to_vec();let ack=r.accept(&bytes).unwrap();s.acknowledge(&ack).unwrap();}
        let complete=r.take_completed().unwrap();assert_eq!(complete.meta().sequence,1);assert_eq!(complete.seal(),&s.seal().unwrap());assert_eq!(complete.surface().compact_storage(),s.cut().compact_storage());
        assert!(complete.meta().area.matches_physical(complete.surface().thawed_area_m2()));assert_eq!(h.compact_metadata().unwrap().sequence,2);
    }
}
