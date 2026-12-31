//! Opt-in native diagnostic, never participates in admission or gameplay.
use std::{io::{Read,Write},path::Path,sync::{Mutex,OnceLock}};

#[derive(Default)]
struct State{
    seq:u64, world:Option<u64>, receipts:[Option<u32>;2], live:[bool;2],
    seat:Option<(usize,[f64;3],bool)>, exiting:bool, resume_hash:Option<String>,
    // Diagnostic receipt only, not a save lane or authority.
    save_count:u32,last_save_hash:Option<String>,
}
static ENABLED:OnceLock<bool>=OnceLock::new();
static STATE:Mutex<State>=Mutex::new(State{seq:0,world:None,receipts:[None,None],live:[false,false],seat:None,exiting:false,resume_hash:None,save_count:0,last_save_hash:None});
pub(crate) fn enabled()->bool{*ENABLED.get_or_init(||std::env::var("FOREST_STATION_NATIVE_QA").as_deref()==Ok("1")
    &&std::env::var("FOREST_PLANET_GENERATION_V2").as_deref()==Ok("1"))}
pub(crate) fn cents(v:f64)->Option<u64>{(v.is_finite()&&v>=0.&&v*100.<u64::MAX as f64).then(||(v*100.).round() as u64)}
fn quoted(v:&str)->String{
    let mut out=String::from("\"");
    for c in v.chars(){match c{'"'=>out.push_str("\\\""),'\\'=>out.push_str("\\\\"),c if c.is_control()=>out.push_str(&format!("\\u{:04x}",c as u32)),c=>out.push(c)}}
    out.push('"');out
}
fn emit(s:&mut State,event:&str,fields:&str){
    let Some(w)=s.world else{return;};s.seq=s.seq.saturating_add(1);
    let _=writeln!(std::io::stdout().lock(),"WORLD_STATION_QA {{\"event\":\"{event}\",\"pid\":{},\"generation\":2,\"world\":\"{w:016x}\",\"seq\":{}{fields}}}",std::process::id(),s.seq);
}
fn update(w:u64,f:impl FnOnce(&mut State)){
    if !enabled(){return;} if let Ok(mut s)=STATE.lock(){if s.world==Some(w){f(&mut s);}}
}
pub(crate) fn fnv(bytes:&[u8])->u64{bytes.iter().fold(0xcbf29ce484222325,|h,&v|(h^u64::from(v)).wrapping_mul(0x100000001b3))}
fn file_fnv(path:&Path)->Option<u64>{let mut r=std::fs::File::open(path).ok()?;let mut buf=[0;8192];let mut h=0xcbf29ce484222325u64;
    loop{let n=r.read(&mut buf).ok()?;if n==0{return Some(h);}for &v in &buf[..n]{h=(h^u64::from(v)).wrapping_mul(0x100000001b3);}}}
pub(crate) fn before_resume(path:&Path){if enabled(){if let Ok(mut s)=STATE.lock(){s.resume_hash=sha_file(path);}}}
pub(crate) fn release(w:u64,stage:u8,resume:bool,balance:f64,owned:&[bool;5],seated:bool,path:&Path){
    if !enabled(){return;} let Some(balance)=cents(balance)else{return;};let Ok(mut s)=STATE.lock()else{return;};
    if !resume{s.receipts=[None,None];s.save_count=0;s.last_save_hash=None;}else if s.world!=Some(w){return;}
    s.world=Some(w);s.live=[false,false];s.seat=None;s.exiting=false;
    let suffix=if resume{
        let Some(hash)=sha_file(path)else{return;};if s.resume_hash.as_deref()!=Some(&hash)||seated{return;}
        let owned=owned.iter().enumerate().filter_map(|(i,&v)|v.then_some(i)).collect::<Vec<_>>();
        format!(",\"owned\":{owned:?},\"seat\":null,\"checkpoint_sha256\":\"{hash}\"")
    }else{String::new()};
    emit(&mut s,"released",&format!(",\"stage\":{stage},\"role\":\"Solo\",\"base_ready\":true,\"resume\":{resume},\"balance_cents\":{balance}{suffix}"));
}
pub(crate) fn paid(w:u64,station:bool,key:usize,seq:u32,price:f64,before:f64,after:f64){
    let (Some(p),Some(b),Some(a))=(cents(price),cents(before),cents(after))else{return;};
    update(w,|s|{if station{if !(1..=2).contains(&key){return;}s.receipts[key-1]=Some(seq);}
        let (kind,field)=if station{("station_paid","stage")}else{("vehicle_paid","tier")};
        emit(s,kind,&format!(",\"{field}\":{key},\"receipt_seq\":{seq},\"price_cents\":{p},\"before_cents\":{b},\"after_cents\":{a}"));});
}
pub(crate) fn station_live(w:u64,key:usize,path:&str,pin:u64,witness:&[u8]){
    update(w,|s|{if !(1..=2).contains(&key)||s.live[key-1]||witness.is_empty(){return;}
        let Some(seq)=s.receipts[key-1]else{return;};s.live[key-1]=true;
        emit(s,"station_live",&format!(",\"stage\":{key},\"receipt_seq\":{seq},\"root_visible\":true,\"support_ready\":true,\"source_path\":{},\"source_fnv64\":\"{pin:016x}\",\"foundation_witness\":\"{:016x}\"",quoted(path),fnv(witness)));});
}
pub(crate) fn seat(w:u64,tier:usize,position:[f64;3],root:&Path,path:&str){
    update(w,|s|{if !position.iter().all(|v|v.is_finite())||s.exiting{return;}
        match s.seat{
            None=>{let Some(pin)=file_fnv(&root.join(path))else{return;};s.seat=Some((tier,position,false));
                emit(s,"vehicle_enter",&format!(",\"tier\":{tier},\"position\":{position:?},\"original_model_ready\":true,\"source_path\":{},\"source_fnv64\":\"{pin:016x}\"",quoted(path)));},
            Some((prior,start,false)) if prior==tier&&start.iter().zip(position).map(|(a,b)|(a-b).powi(2)).sum::<f64>()>=1.=>{
                s.seat=Some((tier,start,true));emit(s,"vehicle_pose",&format!(",\"tier\":{tier},\"position\":{position:?},\"current_seat\":true"));},
            _=>{}
        }});
}
pub(crate) fn exit_pending(w:u64){update(w,|s|{if s.seat.is_some(){s.exiting=true;}});}
pub(crate) fn awaiting_exit(w:u64)->bool{if !enabled(){return false;}STATE.lock().is_ok_and(|s|s.world==Some(w)&&s.exiting)}
pub(crate) fn foot(w:u64){update(w,|s|{if s.exiting{if let Some((tier,_,_))=s.seat.take(){emit(s,"vehicle_exit",&format!(",\"tier\":{tier},\"foot_ready\":true"));}s.exiting=false;}});}
pub(crate) fn save(w:u64,stage:u8,balance:f64,owned:&[bool;5],path:&Path){
    if !enabled(){return;}let (Some(balance),Some(hash))=(cents(balance),sha_file(path))else{return;};
    let owned=owned.iter().enumerate().filter_map(|(i,&v)|v.then_some(i)).collect::<Vec<_>>();
    update(w,|s|{s.save_count=s.save_count.saturating_add(1);s.last_save_hash=Some(hash.clone());emit(s,"save",&format!(",\"stage\":{stage},\"balance_cents\":{balance},\"owned\":{owned:?},\"slot\":{},\"checkpoint_sha256\":\"{hash}\"",quoted(&path.to_string_lossy())));});
}
/// Read-only proof observation of the existing successful native writer.
/// No receipt is created here, and existing full Station QA JSON is unchanged.
pub(crate) fn proof_save_receipt()->Option<(u32,String)>{
    if !enabled(){return None;} let s=STATE.lock().ok()?;Some((s.save_count,s.last_save_hash.clone()?))
}
pub(crate) fn proof_resume_hash()->Option<String>{if !enabled(){return None;}STATE.lock().ok()?.resume_hash.clone()}
pub(crate) fn proof_sha_file(path:&Path)->Option<String>{sha_file(path)}
// SHA-256 over exact private bytes: no dependency, process or mutation.
// The checkpoint loader already bounds supported checkpoint size.
fn sha_file(path:&Path)->Option<String>{
    let mut f=std::fs::File::open(path).ok()?;let mut h=Sha::new();let mut b=[0;8192];
    loop{let n=f.read(&mut b).ok()?;if n==0{break;}h.push(&b[..n]);}
    Some(h.finish())
}
struct Sha{h:[u32;8],tail:[u8;64],n:usize,len:u64}
impl Sha{
    fn new()->Self{Self{h:[0x6a09e667,0xbb67ae85,0x3c6ef372,0xa54ff53a,0x510e527f,0x9b05688c,0x1f83d9ab,0x5be0cd19],tail:[0;64],n:0,len:0}}
    fn push(&mut self,mut b:&[u8]){self.len=self.len.wrapping_add(b.len() as u64);
        while !b.is_empty(){let n=(64-self.n).min(b.len());self.tail[self.n..self.n+n].copy_from_slice(&b[..n]);self.n+=n;b=&b[n..];
            if self.n==64{self.block();self.n=0;}}
    }
    fn finish(mut self)->String{let bits=self.len.wrapping_mul(8);self.push(&[128]);while self.n!=56{self.push(&[0]);}self.push(&bits.to_be_bytes());
        self.h.iter().map(|h|format!("{h:08x}")).collect()}
    fn block(&mut self){
        const K:[u32;64]=[0x428a2f98,0x71374491,0xb5c0fbcf,0xe9b5dba5,0x3956c25b,0x59f111f1,0x923f82a4,0xab1c5ed5,
        0xd807aa98,0x12835b01,0x243185be,0x550c7dc3,0x72be5d74,0x80deb1fe,0x9bdc06a7,0xc19bf174,
        0xe49b69c1,0xefbe4786,0x0fc19dc6,0x240ca1cc,0x2de92c6f,0x4a7484aa,0x5cb0a9dc,0x76f988da,
        0x983e5152,0xa831c66d,0xb00327c8,0xbf597fc7,0xc6e00bf3,0xd5a79147,0x06ca6351,0x14292967,
        0x27b70a85,0x2e1b2138,0x4d2c6dfc,0x53380d13,0x650a7354,0x766a0abb,0x81c2c92e,0x92722c85,
        0xa2bfe8a1,0xa81a664b,0xc24b8b70,0xc76c51a3,0xd192e819,0xd6990624,0xf40e3585,0x106aa070,
        0x19a4c116,0x1e376c08,0x2748774c,0x34b0bcb5,0x391c0cb3,0x4ed8aa4a,0x5b9cca4f,0x682e6ff3,
        0x748f82ee,0x78a5636f,0x84c87814,0x8cc70208,0x90befffa,0xa4506ceb,0xbef9a3f7,0xc67178f2];
        let mut w=[0u32;64];for (i,b) in self.tail.chunks_exact(4).enumerate(){w[i]=u32::from_be_bytes(b.try_into().unwrap());}
        for i in 16..64{let x=w[i-15];let y=w[i-2];w[i]=w[i-16].wrapping_add(x.rotate_right(7)^x.rotate_right(18)^(x>>3)).wrapping_add(w[i-7]).wrapping_add(y.rotate_right(17)^y.rotate_right(19)^(y>>10));}
        let [mut a,mut b,mut c,mut d,mut e,mut f,mut g,mut h]=self.h;
        for i in 0..64{let t=h.wrapping_add(e.rotate_right(6)^e.rotate_right(11)^e.rotate_right(25)).wrapping_add((e&f)^(!e&g)).wrapping_add(K[i]).wrapping_add(w[i]);
            let u=(a.rotate_right(2)^a.rotate_right(13)^a.rotate_right(22)).wrapping_add((a&b)^(a&c)^(b&c));h=g;g=f;f=e;e=d.wrapping_add(t);d=c;c=b;b=a;a=t.wrapping_add(u);}
        for (x,y) in self.h.iter_mut().zip([a,b,c,d,e,f,g,h]){*x=x.wrapping_add(y);}
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn sha_vectors(){let mut s=Sha::new();s.push(b"a");s.push(b"bc");assert_eq!(s.finish(),"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(Sha::new().finish(),"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");}
    #[test]fn json_escape(){assert_eq!(quoted("C:\\a\"\n"),"\"C:\\\\a\\\"\\u000a\"");}
}
