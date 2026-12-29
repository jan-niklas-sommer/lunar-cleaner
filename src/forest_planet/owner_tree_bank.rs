//! E244/E281 explicit immutable HD tree-bank identity. Not a second asset
//! loader, save format or release approval. Exact pinned Git-blob bytes are
//! checked once before candidate assets may be consumed. A package manifest
//! marker alone, a runtime path, or a filename is never the proof.
use bevy::prelude::Resource;
use std::{collections::BTreeMap,fs::{self,File},io::Read,path::{Path,PathBuf},time::SystemTime};
#[path="owner_tree_bank_pins.rs"]
mod pins;
#[path="hd_fleet_model_bank.rs"]
pub(crate) mod hd_fleet_model_bank;

pub(crate) const OWNER_TREE_SOURCE_COMMIT:&str="0f0f728d541ad001b0a14cc68d0cc58eb628e73f";
const ORIGINAL_NATURE_COMMIT:&str="ee089a17a467870c480bbabc21356eef60918172";
const MANIFEST:&str="forest/asset-manifest.json";
const MAX_MANIFEST_BYTES:u64=4*1024*1024;
const MAX_FILE_BYTES:u64=16*1024*1024;
const MAX_BANK_BYTES:u64=64*1024*1024;
const MODE:&str="owner-hd-candidate";
struct ExpectedFile {path:&'static str,bytes:u64,oid:&'static str}

/// These are actual reported unscaled LOD0 imported woody AABB values and
/// exact measured canopy slots. Bounds are a broadphase guard only, never a
/// solid collider. Unset slots/LOD mask bits have no authored support proof.
#[derive(Clone,Copy,Debug)]
pub(crate) struct MeasuredFamily {
    pub stem:&'static str,
    pub lod0_sha256:&'static str,
    pub min:[f32;3],pub max:[f32;3],
    pub vertices:usize,pub triangles:usize,pub meshes:usize,
    pub slots:[Option<[f32;4]>;3],pub masks:[u8;3],
}
#[derive(Clone,Copy,PartialEq,Eq)]
struct FileStamp {bytes:u64,modified:SystemTime}
fn stamp(meta:&fs::Metadata)->Result<FileStamp,String>{
    if !meta.is_file(){return Err("owner tree bank expects a regular file".into());}
    Ok(FileStamp{bytes:meta.len(),modified:meta.modified().map_err(|e|format!("tree bank modified stamp: {e}"))?})
}
fn canonical_file(root:&Path,rel:&str)->Result<PathBuf,String>{
    let candidate=root.join(rel).canonicalize().map_err(|e|format!("owner tree bank {rel}: {e}"))?;
    if !candidate.starts_with(root)||!candidate.is_file(){return Err(format!("owner tree bank file outside actual asset root: {rel}"));}
    Ok(candidate)
}
fn marker(root:&Path)->Result<(Option<String>,Option<String>),String>{
    if !root.join(MANIFEST).exists(){return Ok((None,None));}
    let path=canonical_file(root,MANIFEST)?;
    let file=File::open(path).map_err(|e|format!("owner tree manifest: {e}"))?;
    if file.metadata().map_err(|e|e.to_string())?.len()>MAX_MANIFEST_BYTES{return Err("owner tree manifest exceeds bounded size".into());}
    let mut text=String::new();file.take(MAX_MANIFEST_BYTES+1).read_to_string(&mut text).map_err(|e|format!("owner tree manifest: {e}"))?;
    if text.len() as u64>MAX_MANIFEST_BYTES{return Err("owner tree manifest changed/too large".into());}
    // Packager writes indent=2, sort_keys=True. These exact top-level fields
    // detect candidate mode; their text is never trusted as byte identity.
    let field=|key:&str|->Result<Option<String>,String>{
        let prefix=format!("  \"{key}\":");let mut seen=None;
        for line in text.lines().filter(|l|l.starts_with(&prefix)){
            if seen.is_some(){return Err(format!("duplicate owner tree manifest field {key}"));}
            let val=line[prefix.len()..].trim().trim_end_matches(',').trim();
            let val=val.strip_prefix('"').and_then(|v|v.strip_suffix('"')).filter(|v|v.len()<=128&&v.chars().all(|c|c.is_ascii_alphanumeric()||c=='-'||c=='_'))
                .ok_or_else(||format!("invalid owner tree manifest field {key}"))?;
            seen=Some(val.to_owned());
        }
        Ok(seen)
    };
    Ok((field("nature_profile")?,field("tree_source_commit")?))
}

/// Explicit opt-in token. Private fields prevent manufacturing a verified
/// candidate from a manifest or caller-supplied arbitrary digest. Separate
/// native/save/coop integration must bind `profile_tag` into the frozen world
/// profile before using this bank; constructing this token alone does not
/// activate anything. Never reload this candidate in place.
#[derive(Resource)]
pub(crate) struct VerifiedOwnerTreeBank {
    root:PathBuf,
    stamps:BTreeMap<&'static str,FileStamp>,
    valid:bool,
}
impl VerifiedOwnerTreeBank {
    /// Call before the one actual AssetServer/scene opens the explicit
    /// fieldbook candidate. Original default remains unchanged. Detect the
    /// known HD package's unique aliases/manifest even without opt-in, so old
    /// bank physics/anchors cannot accidentally run on these replacement GLBs.
    pub(crate) fn requested(root:&Path,explicit_fieldbook:bool)->Result<Option<Self>,String>{
        let explicit=match std::env::var_os("FOREST_OWNER_TREE_BANK"){
            None=>false,Some(v) if v=="0"=>false,Some(v) if v=="1"=>true,
            _=>return Err("FOREST_OWNER_TREE_BANK must be 0 or 1".into()),
        };
        Self::verify_selected(root,explicit_fieldbook,explicit)
    }
    /// Typed selection for the future actual approved entry and the existing
    /// development wrapper. The bool selects a verification request, NOT a
    /// manufactured verified bank or permission to activate it. Both routes
    /// use this exact same pinned original file and manifest/alias proof.
    pub(crate) fn verify_selected(root:&Path,explicit_fieldbook:bool,explicit:bool)->Result<Option<Self>,String>{
        let root=root.canonicalize().map_err(|e|format!("actual asset root: {e}"))?;
        let (mode,commit)=marker(&root)?;
        let aliases=pins::PINS.iter().filter(|p|p.path.starts_with("forest/texturen/"));
        let has_aliases=aliases.clone().any(|p|fs::symlink_metadata(root.join(p.path)).is_ok());
        if !explicit {
            if mode.is_some()||commit.is_some()||has_aliases{return Err("non-default nature package requires explicit verified owner tree bank; no legacy collision/anchors on HD bytes".into());}
            return Ok(None);
        }
        if !explicit_fieldbook||mode.as_deref()!=Some(MODE)||commit.as_deref()!=Some(OWNER_TREE_SOURCE_COMMIT){
            return Err("HD requires explicit Forest fieldbook and exact owner-hd-candidate manifest".into());
        }
        let mut stamps=BTreeMap::new();let mut bytes=0u64;
        for p in &pins::PINS {
            bytes=bytes.checked_add(p.bytes).filter(|v|*v<=MAX_BANK_BYTES).ok_or("owner tree bank byte budget")?;
            let proof=verify_file(&root,p)?;
            if stamps.insert(p.path,proof).is_some(){return Err("duplicate pinned tree bank path".into());}
        }
        if stamps.len()!=147{return Err("incomplete exact owner tree bank".into());}
        Ok(Some(Self{root,stamps,valid:true}))
    }
    pub(crate) fn profile_tag(&self)->Option<u64>{self.valid.then_some(pins::HD_PROFILE_TAG)}
    pub(crate) fn verified_root(&self)->Option<&Path>{self.valid.then_some(self.root.as_path())}
    pub(crate) fn source_commit(&self)->&'static str{OWNER_TREE_SOURCE_COMMIT}
    pub(crate) fn original_other_commit(&self)->&'static str{ORIGINAL_NATURE_COMMIT}
    pub(crate) fn matches_root(&self,root:&Path)->bool{self.valid&&root.canonicalize().is_ok_and(|p|p==self.root)}
    pub(crate) fn family(&self,stem:&str)->Option<&'static MeasuredFamily>{
        self.valid.then_some(())?;pins::MEASURED_FAMILIES.iter().find(|f|f.stem==stem)
    }
    pub(crate) fn families(&self)->Option<&'static [MeasuredFamily;13]>{self.valid.then_some(&pins::MEASURED_FAMILIES)}
    pub(crate) fn known_path(path:&Path)->bool{pins::PINS.iter().any(|p|path==Path::new(p.path))}
    /// Check once on a new actual model instance/LOD acquisition. The exact
    /// SHA1 was checked at bank start; a changed file stamp denies the cached
    /// immutable proof. Hot reload must be disabled and actual asset changes
    /// invalidate the token, never silently accept a replacement.
    pub(crate) fn unchanged_file(&self,path:&Path)->bool{
        if !self.valid{return false;}
        let Some(p)=pins::PINS.iter().find(|p|path==Path::new(p.path))else{return false;};
        canonical_file(&self.root,p.path).and_then(|p|fs::metadata(p).map_err(|e|e.to_string()))
            .and_then(|m|stamp(&m)).is_ok_and(|s|self.stamps.get(p.path)==Some(&s))
    }
    pub(crate) fn invalidate(&mut self){self.valid=false;}
}

/// Small immutable source proof reused by independently selected original
/// geometry. It shares the exact bounded Git-blob verifier (not a second
/// hash/manifest). The caller must bind the proof to its real AssetServer.
pub(crate) struct VerifiedPinnedAsset{root:PathBuf,pin:ExpectedFile,stamp:FileStamp}
impl VerifiedPinnedAsset{
    pub(crate) fn verify(root:&Path,path:&'static str,bytes:u64,oid:&'static str)->Result<Self,String>{
        let root=root.canonicalize().map_err(|e|format!("actual asset root: {e}"))?;
        let pin=ExpectedFile{path,bytes,oid};let stamp=verify_file(&root,&pin)?;
        Ok(Self{root,pin,stamp})
    }
    pub(crate) fn matches_root(&self,root:&Path)->bool{root.canonicalize().is_ok_and(|p|p==self.root)}
    pub(crate) fn unchanged(&self)->bool{
        canonical_file(&self.root,self.pin.path).and_then(|p|fs::metadata(p).map_err(|e|e.to_string()))
            .and_then(|m|stamp(&m)).is_ok_and(|s|s==self.stamp)
    }
}

fn verify_file(root:&Path,p:&ExpectedFile)->Result<FileStamp,String>{
    if p.bytes==0||p.bytes>MAX_FILE_BYTES{return Err(format!("invalid pinned file size: {}",p.path));}
    let path=canonical_file(root,p.path)?;
    let mut file=File::open(path).map_err(|e|format!("owner tree bank {}: {e}",p.path))?;
    let before=stamp(&file.metadata().map_err(|e|e.to_string())?)?;
    if before.bytes!=p.bytes{return Err(format!("owner tree bank wrong file length: {}",p.path));}
    let hash=git_blob_hash(&mut file,p.bytes).map_err(|e|format!("owner tree bank {}: {e}",p.path))?;
    if hex(hash)!=p.oid||stamp(&file.metadata().map_err(|e|e.to_string())?)?!=before{
        return Err(format!("owner tree bank exact Git blob mismatch: {}",p.path));
    }
    Ok(before)
}
fn hex(hash:[u8;20])->String{let mut result=String::with_capacity(40);for b in hash{use std::fmt::Write;write!(&mut result,"{b:02x}").expect("string format");}result}
fn git_blob_hash(reader:&mut impl Read,bytes:u64)->Result<[u8;20],String>{
    let mut hash=GitBlobSha1::new();hash.update(format!("blob {bytes}\0").as_bytes());
    let mut buf=[0u8;64*1024];let mut left=bytes;
    while left>0{let n=left.min(buf.len() as u64) as usize;reader.read_exact(&mut buf[..n]).map_err(|e|e.to_string())?;hash.update(&buf[..n]);left-=n as u64;}
    if reader.read(&mut buf[..1]).map_err(|e|e.to_string())?!=0{return Err("file has excess bytes".into());}
    Ok(hash.finish())
}

// Standard streaming SHA-1 for *Git content identity only*. No credential,
// signature/security-sensitive use, no new dependency, no runtime Git/CLI.
struct GitBlobSha1{h:[u32;5],tail:[u8;64],used:usize,len:u64}
impl GitBlobSha1 {
    fn new()->Self{Self{h:[0x67452301,0xefcdab89,0x98badcfe,0x10325476,0xc3d2e1f0],tail:[0;64],used:0,len:0}}
    fn update(&mut self,mut data:&[u8]){
        self.len+=data.len() as u64;
        if self.used!=0{
            let n=(64-self.used).min(data.len());self.tail[self.used..self.used+n].copy_from_slice(&data[..n]);self.used+=n;data=&data[n..];
            if self.used<64{return;}let block=self.tail;self.compress(&block);self.used=0;
        }
        while data.len()>=64 {let (block,rest)=data.split_at(64);self.compress(block.try_into().expect("64-byte block"));data=rest;}
        self.tail[..data.len()].copy_from_slice(data);self.used=data.len();
    }
    fn compress(&mut self,block:&[u8;64]){
        let mut w=[0u32;80];for (i,word) in block.chunks_exact(4).enumerate(){w[i]=u32::from_be_bytes(word.try_into().expect("four bytes"));}
        for i in 16..80{w[i]=(w[i-3]^w[i-8]^w[i-14]^w[i-16]).rotate_left(1);}
        let [mut a,mut b,mut c,mut d,mut e]=self.h;
        for (i,&word) in w.iter().enumerate(){
            let (f,k)=match i{0..=19=>((b&c)|(!b&d),0x5a827999),20..=39=>(b^c^d,0x6ed9eba1),40..=59=>((b&c)|(b&d)|(c&d),0x8f1bbcdc),_=>(b^c^d,0xca62c1d6)};
            let t=a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(word);
            e=d;d=c;c=b.rotate_left(30);b=a;a=t;
        }
        for (h,v) in self.h.iter_mut().zip([a,b,c,d,e]){*h=h.wrapping_add(v);}
    }
    fn finish(mut self)->[u8;20]{
        let bits=self.len*8;let mut pad=[0u8;64];pad[0]=0x80;
        let n=if self.used<56{56-self.used}else{120-self.used};self.update(&pad[..n]);self.update(&bits.to_be_bytes());
        let mut hash=[0;20];for (slot,v) in hash.chunks_exact_mut(4).zip(self.h){slot.copy_from_slice(&v.to_be_bytes());}hash
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn exact_known_git_blob_vectors_and_length(){
        assert_eq!(hex(git_blob_hash(&mut &b""[..],0).unwrap()),"e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
        assert_eq!(hex(git_blob_hash(&mut &b"hello"[..],5).unwrap()),"b6fc4c620b67d95f953a5c1c1230aaab5db5a1b0");
        assert!(git_blob_hash(&mut &b"short"[..],6).is_err());assert!(git_blob_hash(&mut &b"extra"[..],4).is_err());
        let mut hash=GitBlobSha1::new();for part in [b"a".as_slice(),b"b".as_slice(),b"c".as_slice()]{hash.update(part);}
        assert_eq!(hex(hash.finish()),"a9993e364706816aba3e25717850c26c9cd0d89d");
    }
    #[test] fn exact_pinned_inventory_and_measured_slots(){
        assert_eq!(pins::PINS.len(),147);assert_eq!(pins::PINS.iter().filter(|p|p.path.starts_with("forest/texturen/")).count(),15);
        assert_eq!(pins::MEASURED_FAMILIES.iter().flat_map(|f|f.slots.iter()).filter(|s|s.is_some()).count(),35);
        for f in &pins::MEASURED_FAMILIES {
            assert!(f.min.iter().zip(f.max).all(|(&a,b)|a.is_finite()&&b.is_finite()&&a<=b));
            let mask=f.slots.iter().enumerate().fold(0u8,|m,(i,s)|m|if s.is_some(){1<<i}else{0});assert_eq!(mask,f.masks[0]);
            assert!(f.masks.iter().all(|&m|m&!mask==0));
            assert!(pins::PINS.iter().any(|p|p.path==format!("forest/nature/{}_lod0.glb",f.stem)));
        }
    }
}
