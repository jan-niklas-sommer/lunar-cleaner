//! Immutable original GLB inventory for the selected normal HD Fleet hull.
//! Reuses the existing exact Git-blob verifier. No second asset loader,
//! runtime Git command, physics or mutation of the model source.
use super::{ExpectedFile,FileStamp,canonical_file,stamp,verify_file};
use bevy::prelude::Resource;
use std::{collections::BTreeMap,fs,path::{Path,PathBuf}};

// Same ordered tier IDs and LODs as the one existing Fleet art registry.
// These exact original GLBs provided the outward hull and dynamic-wheel
// measurements documented in E267-HD-vehicle-hull.md.
const PINS:[ExpectedFile;15]=[
    ExpectedFile{path:"models/waldflotte/front/gelaendewagen_lod0.glb",bytes:1301696,oid:"cc6921df9219142610fb03c709627779a1aa8a35"},
    ExpectedFile{path:"models/waldflotte/front/gelaendewagen_lod1.glb",bytes:439624,oid:"c88a5afb16020fe5f9c2d19a7c2b8f44d2d940f8"},
    ExpectedFile{path:"models/waldflotte/front/gelaendewagen_lod2.glb",bytes:139580,oid:"df23358df275ad73ec6185061d17683969ebae5a"},
    ExpectedFile{path:"models/waldflotte/front/buschflugzeug_lod0.glb",bytes:1276292,oid:"cfe849ce67193ae3cd583200874f5ec6639beb98"},
    ExpectedFile{path:"models/waldflotte/front/buschflugzeug_lod1.glb",bytes:418968,oid:"34705a329b12fcf7a4568bbb926b1315a5190b08"},
    ExpectedFile{path:"models/waldflotte/front/buschflugzeug_lod2.glb",bytes:143128,oid:"013183b0f02e99440473fffc1a80d6b7bd64b399"},
    ExpectedFile{path:"models/waldflotte/front/unimog_lod0.glb",bytes:1350428,oid:"28d4ca3434d2bc71125ef92fa63dfc9001ae2a80"},
    ExpectedFile{path:"models/waldflotte/front/unimog_lod1.glb",bytes:470736,oid:"96f845b5d86ad545985d742e6cb46aa300d781dc"},
    ExpectedFile{path:"models/waldflotte/front/unimog_lod2.glb",bytes:156812,oid:"32634cf1537439714d09efc7d74d9742cacee0e1"},
    ExpectedFile{path:"models/waldflotte/front/hovercraft_lod0.glb",bytes:1313236,oid:"46ffe0d00ad773e672feafdbab544e44df786005"},
    ExpectedFile{path:"models/waldflotte/front/hovercraft_lod1.glb",bytes:440596,oid:"f7d1f8d1bfd5d03cd8b32ad9e4fda39be226ab57"},
    ExpectedFile{path:"models/waldflotte/front/hovercraft_lod2.glb",bytes:147460,oid:"a8630ab5812ffaa7d6270f215135b6eb5fe695f8"},
    ExpectedFile{path:"models/waldflotte/ufo/ufo_lod0.glb",bytes:1766860,oid:"0f2ab5edb26bdb7b31ab24e0ebd8006689573f11"},
    ExpectedFile{path:"models/waldflotte/ufo/ufo_lod1.glb",bytes:844160,oid:"263b95f625d650a8f9fdf1a678002ff2473c9777"},
    ExpectedFile{path:"models/waldflotte/ufo/ufo_lod2.glb",bytes:362576,oid:"234bc71ea52e6a264727b303efb67023df917340"},
];
const MAX_BANK_BYTES:u64=32*1024*1024;
// Recipe 1: original resting ENVELOPES, mechanical swept short orientation
// boxes with proved conservative arc/pad, actual articulated heads + low
// steered-wheel extrema, exact current HD wood triangle SAT. Changing these
// physical bounds or original models requires a new explicit profile.
const HULL_RECIPE_VERSION:u32=1;
fn frozen_inventory()->Vec<u8>{
    let mut bytes=b"forest-hd-fleet-original-hulls-v1".to_vec();
    bytes.extend_from_slice(&HULL_RECIPE_VERSION.to_le_bytes());
    bytes.extend_from_slice(&(PINS.len() as u16).to_le_bytes());
    for p in &PINS {
        bytes.extend_from_slice(&(p.path.len() as u16).to_le_bytes());bytes.extend_from_slice(p.path.as_bytes());
        bytes.extend_from_slice(&p.bytes.to_le_bytes());bytes.extend_from_slice(p.oid.as_bytes());
    }
    bytes
}
fn identity_tag(bytes:&[u8])->u64{bytes.iter().fold(0xcbf29ce484222325_u64,|h,&v|(h^u64::from(v)).wrapping_mul(0x100000001b3))}

/// Private successful actual file proof. No public deserialization or
/// constructor from just a tag/manifest/name. The live owner freezes its
/// canonical exact bytes only after this verification of the selected root.
#[derive(Resource)]
pub(crate) struct VerifiedHdFleetModelBank {
    root:PathBuf,stamps:BTreeMap<&'static str,FileStamp>,frozen:Vec<u8>,tag:u64,valid:bool,
}
impl VerifiedHdFleetModelBank {
    pub(crate) fn verify(root:&Path)->Result<Self,String>{
        let root=root.canonicalize().map_err(|e|format!("HD Fleet original root: {e}"))?;
        let mut stamps=BTreeMap::new();let mut total=0_u64;
        for p in &PINS {
            total=total.checked_add(p.bytes).filter(|v|*v<=MAX_BANK_BYTES).ok_or("HD Fleet original byte budget")?;
            let proof=verify_file(&root,p)?;
            if stamps.insert(p.path,proof).is_some(){return Err("duplicate HD Fleet original pin".into());}
        }
        if stamps.len()!=15{return Err("incomplete original HD Fleet bank".into());}
        let frozen=frozen_inventory();let tag=identity_tag(&frozen);
        if tag==0{return Err("invalid original HD Fleet recipe identity".into());}
        Ok(Self{root,stamps,frozen,tag,valid:true})
    }
    pub(crate) fn profile_tag(&self)->Option<u64>{self.valid.then_some(self.tag)}
    pub(crate) fn frozen_bytes(&self)->Option<&[u8]>{self.valid.then_some(self.frozen.as_slice())}
    pub(crate) fn matches_root(&self,root:&Path)->bool{self.valid&&root.canonicalize().is_ok_and(|p|p==self.root)}
    pub(crate) fn model_path(tier:usize,lod:u8)->Option<&'static str>{
        if tier>=5||lod>2{return None;}Some(PINS[tier*3+usize::from(lod)].path)
    }
    pub(crate) fn known_path(path:&Path)->bool{PINS.iter().any(|p|path==Path::new(p.path))}
    pub(crate) fn unchanged_file(&self,path:&Path)->bool{
        if !self.valid{return false;}
        let Some(p)=PINS.iter().find(|p|path==Path::new(p.path))else{return false;};
        canonical_file(&self.root,p.path).and_then(|p|fs::metadata(p).map_err(|e|e.to_string()))
            .and_then(|m|stamp(&m)).is_ok_and(|actual|self.stamps.get(p.path)==Some(&actual))
    }
    pub(crate) fn invalidate(&mut self){self.valid=false;}
}

#[cfg(test)]
mod source_tests {
    use super::*;
    #[test]
    fn original_order_and_recipe_are_explicit(){
        assert_eq!(PINS.len(),15);assert!(PINS.iter().all(|p|p.oid.len()==40&&p.bytes>0));
        assert_eq!(VerifiedHdFleetModelBank::model_path(0,0),Some("models/waldflotte/front/gelaendewagen_lod0.glb"));
        assert_eq!(VerifiedHdFleetModelBank::model_path(4,2),Some("models/waldflotte/ufo/ufo_lod2.glb"));
        assert!(VerifiedHdFleetModelBank::model_path(5,0).is_none());assert!(VerifiedHdFleetModelBank::model_path(0,3).is_none());
        assert_ne!(identity_tag(&frozen_inventory()),0);
    }
}
