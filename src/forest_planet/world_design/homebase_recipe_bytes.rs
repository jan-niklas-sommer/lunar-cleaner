//! Only an exact, terminal import-module declaration is nonphysical. The
//! original full physical body is still pinned by all the original consumers;
//! a changed physical source byte or any different suffix fails closed.
const ALL:&[u8]=include_bytes!("../global_homebase.rs");
const fn ends(a:&[u8],b:&[u8])->bool{
    if a.len()<b.len(){return false;}
    let mut i=0;while i<b.len(){if a[a.len()-b.len()+i]!=b[i]{return false;}i+=1;}true
}
const LF:&[u8]=b"#[path = \"world_design/imported_station.rs\"] mod imported_station;\n";
const CRLF:&[u8]=b"#[path = \"world_design/imported_station.rs\"] mod imported_station;\r\n";
pub(super) const PHYSICAL:&[u8]=if ends(ALL,LF){ALL.split_at(ALL.len()-LF.len()).0}
    else if ends(ALL,CRLF){ALL.split_at(ALL.len()-CRLF.len()).0}else{ALL};
