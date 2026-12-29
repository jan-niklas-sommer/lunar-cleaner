//! E249 original village/Base source broad envelopes for a future
//! independently proven open-field ray. Pin actual original base + frost
//! LODs, scan the one existing AssetServer's real CPU source meshes, include
//! all native fixed-pivot motions and actual authored frost projection.
//! No second rendered scene, collider, wallet, world clock or optical grant.
use super::{capture_source_graph,checked_bank,frozen_motion_recipe_bytes,reviewed_native_motion,
    upper_norm,OriginalStaticEnvelope,OriginalNatureSourceInventory,SourceEnvelope,
    MAX_BANK_MESH_IDS,MAX_MODEL_RADIUS_M,TRS_ROUND_FACTOR,TRS_ROUND_ABS_M,ICE_SKIN_MAX_MODEL_M,LODS};
use crate::{
    global_decor_render::building_paths,
    global_decor_stream::DecorLod,
    global_vegetation_icicles::owner_tree_bank::{VerifiedOwnerTreeBank,VerifiedPinnedAsset},
    preview_world_placements::PlacementId,
    preview_world_support::{BuildingFrame,NormalHomebasePlan,SupportedBuilding,HOMEBASE_MODEL_PATH,
        NORMAL_HOMEBASE_MODEL_BYTES,NORMAL_HOMEBASE_MODEL_GIT_BLOB},
    layout::ForestLayout,terrain::ForestTerrain,
};
use bevy::{asset::AssetId,math::DVec3,prelude::*,world_serialization::WorldAsset};
use std::{collections::{BTreeMap,BTreeSet},path::{Path,PathBuf}};

const STRUCTURE_SOURCE_COMMIT:&str="fceb77944c69112cbd0a5e858624a7460fbd9545";
const STRUCTURE_MODEL_COUNT:usize=8;
const STRUCTURE_SOURCE_COUNT:usize=49;
const MAX_APPROACH_STEPS:usize=256;
// Actual pre-existing canonical village placement models only. Other
// authored decorative village packs are not currently placed here; a new
// canonical placement or new profile must extend this exact source closure.
const MODELS:[&str;8]=[
    "villages/haeuser/huette_ausguck","villages/haeuser/huette_baecker",
    "villages/haeuser/huette_fischer","villages/haeuser/huette_foerster",
    "villages/haeuser/huette_kraeuter","villages/haeuser/huette_weber",
    "villages/nebengebaeude/scheune","villages/nebengebaeude/schuppen",
];
#[derive(Clone,Copy)]
struct StructurePin{path:&'static str,model:&'static str,lod:Option<DecorLod>,frost:bool,bytes:u64,oid:&'static str}
const PINS:[StructurePin;STRUCTURE_SOURCE_COUNT]=[
    StructurePin{path:"forest/claude/villages/haeuser/huette_ausguck_frost_lod0.glb",model:"villages/haeuser/huette_ausguck",lod:Some(DecorLod::Lod0),frost:true,bytes:367888,oid:"310784df571f81904778b64038623c8d21f6de57"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_ausguck_frost_lod1.glb",model:"villages/haeuser/huette_ausguck",lod:Some(DecorLod::Lod1),frost:true,bytes:268192,oid:"134c9bf147d86cd09569a3353b404a73a3adf934"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_ausguck_frost_lod2.glb",model:"villages/haeuser/huette_ausguck",lod:Some(DecorLod::Lod2),frost:true,bytes:197236,oid:"15b7046719351ec0101ad2d4bb746ffc66191105"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_ausguck_lod0.glb",model:"villages/haeuser/huette_ausguck",lod:Some(DecorLod::Lod0),frost:false,bytes:4281408,oid:"45db476bd462542c677dc6911a414ee5fa3c4231"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_ausguck_lod1.glb",model:"villages/haeuser/huette_ausguck",lod:Some(DecorLod::Lod1),frost:false,bytes:2536128,oid:"e760e71003027d0f810689c47685818f3de72cd8"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_ausguck_lod2.glb",model:"villages/haeuser/huette_ausguck",lod:Some(DecorLod::Lod2),frost:false,bytes:1434248,oid:"eaee26f4142db8faf70c9f3da309b89c6e9f9617"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_baecker_frost_lod0.glb",model:"villages/haeuser/huette_baecker",lod:Some(DecorLod::Lod0),frost:true,bytes:425924,oid:"f3d9fc3f850c62f6cc70e0987b987a35bcd10235"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_baecker_frost_lod1.glb",model:"villages/haeuser/huette_baecker",lod:Some(DecorLod::Lod1),frost:true,bytes:304752,oid:"d9a12667fbe16f75946200b90090dc11e17c4c88"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_baecker_frost_lod2.glb",model:"villages/haeuser/huette_baecker",lod:Some(DecorLod::Lod2),frost:true,bytes:218552,oid:"f63c00c3a742aee0ce21241bf9aed7b904e26f53"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_baecker_lod0.glb",model:"villages/haeuser/huette_baecker",lod:Some(DecorLod::Lod0),frost:false,bytes:4479072,oid:"e75f29557e618311db9ab102b20453aedd089d8e"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_baecker_lod1.glb",model:"villages/haeuser/huette_baecker",lod:Some(DecorLod::Lod1),frost:false,bytes:2650212,oid:"11461f38e2c6f39f0a4505aec4d0658f5b6e74c1"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_baecker_lod2.glb",model:"villages/haeuser/huette_baecker",lod:Some(DecorLod::Lod2),frost:false,bytes:1398260,oid:"7ba81cd30551069777a3371e5c7d2606237c9455"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_fischer_frost_lod0.glb",model:"villages/haeuser/huette_fischer",lod:Some(DecorLod::Lod0),frost:true,bytes:346308,oid:"e06d0d8b2aea2c8a86ea86a0a890656e3d51c6a5"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_fischer_frost_lod1.glb",model:"villages/haeuser/huette_fischer",lod:Some(DecorLod::Lod1),frost:true,bytes:243032,oid:"47c1ab6a377d37a4384c8fe391d86a82ba43f205"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_fischer_frost_lod2.glb",model:"villages/haeuser/huette_fischer",lod:Some(DecorLod::Lod2),frost:true,bytes:164364,oid:"45f28cef19578c9464848cafb5dac0840570c333"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_fischer_lod0.glb",model:"villages/haeuser/huette_fischer",lod:Some(DecorLod::Lod0),frost:false,bytes:3628308,oid:"ae605248f2dcb0907bda848f370e82db06785ed4"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_fischer_lod1.glb",model:"villages/haeuser/huette_fischer",lod:Some(DecorLod::Lod1),frost:false,bytes:2181056,oid:"ce0ac82bb636cebf3d15f0171beaae82f1f9d8c1"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_fischer_lod2.glb",model:"villages/haeuser/huette_fischer",lod:Some(DecorLod::Lod2),frost:false,bytes:1210240,oid:"05c2b24db011a9ba71e0f1193de8e65cc2c74a0d"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_foerster_frost_lod0.glb",model:"villages/haeuser/huette_foerster",lod:Some(DecorLod::Lod0),frost:true,bytes:277672,oid:"1fd7a02a1dbc93a8395509f88a001c8c2a6097fc"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_foerster_frost_lod1.glb",model:"villages/haeuser/huette_foerster",lod:Some(DecorLod::Lod1),frost:true,bytes:201768,oid:"837dcf467c884ee113b7b49110b5f20aec0ad819"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_foerster_frost_lod2.glb",model:"villages/haeuser/huette_foerster",lod:Some(DecorLod::Lod2),frost:true,bytes:144396,oid:"ab00f174bcac8d447e1b14f03fe1c9d6c43d28c4"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_foerster_lod0.glb",model:"villages/haeuser/huette_foerster",lod:Some(DecorLod::Lod0),frost:false,bytes:3650140,oid:"72ed269d756df83ce07dc0ffee3ececda5bbc7b0"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_foerster_lod1.glb",model:"villages/haeuser/huette_foerster",lod:Some(DecorLod::Lod1),frost:false,bytes:2195764,oid:"3f506249afd3908959cea8eb672ae5ff1d1d9432"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_foerster_lod2.glb",model:"villages/haeuser/huette_foerster",lod:Some(DecorLod::Lod2),frost:false,bytes:1170472,oid:"a74f8ab5a49de8545cc2ea3cbbefc631f68f4f25"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_kraeuter_frost_lod0.glb",model:"villages/haeuser/huette_kraeuter",lod:Some(DecorLod::Lod0),frost:true,bytes:283240,oid:"bf032e42a41b960e57023deca35c8a9862104c96"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_kraeuter_frost_lod1.glb",model:"villages/haeuser/huette_kraeuter",lod:Some(DecorLod::Lod1),frost:true,bytes:202372,oid:"dc653a2af86b82576978eda043cea903515c0ec5"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_kraeuter_frost_lod2.glb",model:"villages/haeuser/huette_kraeuter",lod:Some(DecorLod::Lod2),frost:true,bytes:145044,oid:"2ebe0bac0fbba4065004ea5b9f077896ec129a2e"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_kraeuter_lod0.glb",model:"villages/haeuser/huette_kraeuter",lod:Some(DecorLod::Lod0),frost:false,bytes:3252548,oid:"9a337871c092b3e4b8067ad7703acfa06ed46fec"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_kraeuter_lod1.glb",model:"villages/haeuser/huette_kraeuter",lod:Some(DecorLod::Lod1),frost:false,bytes:2207972,oid:"f3e1443f60529820e9ddc66bf99c048e761d2733"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_kraeuter_lod2.glb",model:"villages/haeuser/huette_kraeuter",lod:Some(DecorLod::Lod2),frost:false,bytes:1118596,oid:"f86a092a5aa3a10d82447062061083889537ad9c"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_weber_frost_lod0.glb",model:"villages/haeuser/huette_weber",lod:Some(DecorLod::Lod0),frost:true,bytes:363096,oid:"038363a115ea2b5e5cc024a9b1344c1ed13f9d2b"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_weber_frost_lod1.glb",model:"villages/haeuser/huette_weber",lod:Some(DecorLod::Lod1),frost:true,bytes:261164,oid:"2c075c7cc679670170248d4213457183c1fde289"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_weber_frost_lod2.glb",model:"villages/haeuser/huette_weber",lod:Some(DecorLod::Lod2),frost:true,bytes:175956,oid:"fde457ef3726e4fbc741303f589fe7ea40ba44d3"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_weber_lod0.glb",model:"villages/haeuser/huette_weber",lod:Some(DecorLod::Lod0),frost:false,bytes:4113364,oid:"37c8d8a162562ed24e343522e2954c8ea4a06350"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_weber_lod1.glb",model:"villages/haeuser/huette_weber",lod:Some(DecorLod::Lod1),frost:false,bytes:2580564,oid:"6b377f5080cd99f1e5830f82268d1df3760021a3"},
    StructurePin{path:"forest/claude/villages/haeuser/huette_weber_lod2.glb",model:"villages/haeuser/huette_weber",lod:Some(DecorLod::Lod2),frost:false,bytes:1527360,oid:"7597da9b6374dd00ca12057b2ac82e2ce53b2c85"},
    StructurePin{path:"forest/claude/villages/nebengebaeude/scheune_frost_lod0.glb",model:"villages/nebengebaeude/scheune",lod:Some(DecorLod::Lod0),frost:true,bytes:234580,oid:"e2f3c1d2c7849fe69e46994553f3922e17f8c6d5"},
    StructurePin{path:"forest/claude/villages/nebengebaeude/scheune_frost_lod1.glb",model:"villages/nebengebaeude/scheune",lod:Some(DecorLod::Lod1),frost:true,bytes:156348,oid:"c3e5b6cab60f8fdebabe5a696efcfbfcf858f842"},
    StructurePin{path:"forest/claude/villages/nebengebaeude/scheune_frost_lod2.glb",model:"villages/nebengebaeude/scheune",lod:Some(DecorLod::Lod2),frost:true,bytes:87200,oid:"6179622477a208c42a904c9fa3ae99542a2b8599"},
    StructurePin{path:"forest/claude/villages/nebengebaeude/scheune_lod0.glb",model:"villages/nebengebaeude/scheune",lod:Some(DecorLod::Lod0),frost:false,bytes:2573612,oid:"e0408ba4f8a9fb8be0c9ad08c5a2f250b75e492b"},
    StructurePin{path:"forest/claude/villages/nebengebaeude/scheune_lod1.glb",model:"villages/nebengebaeude/scheune",lod:Some(DecorLod::Lod1),frost:false,bytes:1233468,oid:"48958fd7cad25a54a8d6a83c825132813ef2e04e"},
    StructurePin{path:"forest/claude/villages/nebengebaeude/scheune_lod2.glb",model:"villages/nebengebaeude/scheune",lod:Some(DecorLod::Lod2),frost:false,bytes:548572,oid:"a4785fbef3c0d760521ae77d7bfcace9a8407533"},
    StructurePin{path:"forest/claude/villages/nebengebaeude/schuppen_frost_lod0.glb",model:"villages/nebengebaeude/schuppen",lod:Some(DecorLod::Lod0),frost:true,bytes:110400,oid:"d3571d855aff706dba0b9c2483a923a4904757fb"},
    StructurePin{path:"forest/claude/villages/nebengebaeude/schuppen_frost_lod1.glb",model:"villages/nebengebaeude/schuppen",lod:Some(DecorLod::Lod1),frost:true,bytes:77660,oid:"97ffcae879c6722eeb36793d929f62c117e2cf95"},
    StructurePin{path:"forest/claude/villages/nebengebaeude/schuppen_frost_lod2.glb",model:"villages/nebengebaeude/schuppen",lod:Some(DecorLod::Lod2),frost:true,bytes:48048,oid:"8eec2addea124233435e64b5c7cc0beccf4cc496"},
    StructurePin{path:"forest/claude/villages/nebengebaeude/schuppen_lod0.glb",model:"villages/nebengebaeude/schuppen",lod:Some(DecorLod::Lod0),frost:false,bytes:1556160,oid:"8cd06ed5edec5f4a881816b8c774af0f9425f914"},
    StructurePin{path:"forest/claude/villages/nebengebaeude/schuppen_lod1.glb",model:"villages/nebengebaeude/schuppen",lod:Some(DecorLod::Lod1),frost:false,bytes:1066112,oid:"65de4e90d723155825c8895f8c235700bb9eeb2e"},
    StructurePin{path:"forest/claude/villages/nebengebaeude/schuppen_lod2.glb",model:"villages/nebengebaeude/schuppen",lod:Some(DecorLod::Lod2),frost:false,bytes:350072,oid:"78acdaceac7d8e8fb4086610d2576c3aea7ffb9a"},
    StructurePin{path:HOMEBASE_MODEL_PATH,model:"normal-original-base",lod:None,frost:false,
        bytes:NORMAL_HOMEBASE_MODEL_BYTES,oid:NORMAL_HOMEBASE_MODEL_GIT_BLOB},
];
fn exact_pins()->Result<(),String>{
    let mut keys=BTreeSet::new();let mut paths=BTreeSet::new();
    for p in PINS{
        if p.bytes==0||p.oid.len()!=40||!p.oid.bytes().all(|b|b.is_ascii_hexdigit())
            ||!keys.insert((p.model,p.lod,p.frost))||!paths.insert(p.path){
            return Err("duplicate or malformed actual original structure source pin".into());
        }
        if let Some(lod)=p.lod{
            let (base,frost)=building_paths(p.model,lod);
            if !MODELS.contains(&p.model)||p.path!=(if p.frost{frost.as_str()}else{base.as_str()}){
                return Err("pinned original structure does not match canonical building_paths".into());
            }
        }else if p.model!="normal-original-base"||p.path!=HOMEBASE_MODEL_PATH||p.frost{
            return Err("foreign original normal Base source".into());
        }
    }
    for model in MODELS{
        for lod in LODS{
            if !keys.contains(&(model,Some(lod),false))||!keys.contains(&(model,Some(lod),true)){
                return Err("incomplete original village base/frost LOD closure".into());
            }
        }
    }
    if keys.len()!=STRUCTURE_SOURCE_COUNT||!keys.contains(&("normal-original-base",None,false)){
        return Err("incomplete actual selected normal Base/village source list".into());
    }
    Ok(())
}
/// Future explicit optical profile must bind these original source terms
/// PLUS actual selected original Base plan/HD bank. No old profile changes.
pub(crate) fn frozen_structure_source_bytes()->Result<Vec<u8>,String>{
    exact_pins()?;
    let mut out=b"forest-peer-original-structure-bank-v1".to_vec();
    out.extend_from_slice(STRUCTURE_SOURCE_COMMIT.as_bytes());
    for p in PINS{
        out.extend_from_slice(&(p.path.len() as u16).to_le_bytes());out.extend_from_slice(p.path.as_bytes());
        out.extend_from_slice(&p.bytes.to_le_bytes());out.extend_from_slice(p.oid.as_bytes());
    }
    out.extend_from_slice(&frozen_motion_recipe_bytes()?);
    Ok(out)
}

struct StructureSource{proof:VerifiedPinnedAsset,geometry:SourceEnvelope}
/// One source at a time; the actual current loader prepares a pin before
/// requesting Scene0, then supplies the exact actual loaded source handle.
/// A manifest flag or guessed bounds cannot construct a source row.
pub(crate) struct OriginalStructureEnvelopeBuilder{
    root:PathBuf,bank_tag:u64,pending:Option<(usize,VerifiedPinnedAsset)>,
    rows:BTreeMap<usize,StructureSource>,mesh_ids:BTreeSet<AssetId<Mesh>>,
}
impl OriginalStructureEnvelopeBuilder{
    pub(crate) fn begin(world:&World,root:&Path)->Result<Self,String>{
        reviewed_native_motion()?;exact_pins()?;
        let root=root.canonicalize().map_err(|e|format!("original structure asset root: {e}"))?;
        let tag=world.get_resource::<VerifiedOwnerTreeBank>().and_then(VerifiedOwnerTreeBank::profile_tag)
            .ok_or("actual selected original HD profile required")?;
        checked_bank(world,&root,tag)?;
        Ok(Self{root,bank_tag:tag,pending:None,rows:BTreeMap::new(),mesh_ids:BTreeSet::new()})
    }
    pub(crate) fn remaining(&self)->usize{STRUCTURE_SOURCE_COUNT-self.rows.len()}
    pub(crate) fn next(&self)->Option<&'static str>{
        let index=(0..STRUCTURE_SOURCE_COUNT).find(|i|!self.rows.contains_key(i))?;
        Some(PINS[index].path)
    }
    /// Real immutable source bytes are checked before the caller asks the
    /// existing AssetServer to load that Scene0; one bounded pin at a time.
    pub(crate) fn prepare_next(&mut self,world:&World)->Result<&'static str,String>{
        checked_bank(world,&self.root,self.bank_tag)?;
        let index=(0..STRUCTURE_SOURCE_COUNT).find(|i|!self.rows.contains_key(i))
            .ok_or("all exact original structure sources already captured")?;
        let p=PINS[index];
        if let Some((pending,proof))=&self.pending{
            if *pending!=index||!proof.unchanged(){return Err("actual pending original structure source changed".into());}
            return Ok(p.path);
        }
        let proof=VerifiedPinnedAsset::verify(&self.root,p.path,p.bytes,p.oid)?;
        self.pending=Some((index,proof));Ok(p.path)
    }
    pub(crate) fn capture_loaded(&mut self,world:&World,handle:&Handle<WorldAsset>)->Result<(),String>{
        checked_bank(world,&self.root,self.bank_tag)?;
        let (index,proof)=self.pending.as_ref().ok_or("original structure source not pinned before load")?;
        let p=PINS[*index];
        if self.rows.contains_key(index)||self.next()!=Some(p.path)||!proof.matches_root(&self.root)||!proof.unchanged(){
            return Err("foreign or changed actual pending structure source".into());
        }
        // Every source mesh, hidden/neutral geometry, all actual original
        // pivots; frost source gets the actual roof/ice chart Y allowance.
        let row=capture_source_graph(world,Path::new(p.path),handle,p.frost)?;
        if !proof.unchanged()||self.rows.values().any(|r|r.geometry.inventory.scene==row.inventory.scene){
            return Err("changed/duplicate actual original structure Scene0".into());
        }
        let extra=row.meshes.difference(&self.mesh_ids).count();
        if self.mesh_ids.len().checked_add(extra).is_none_or(|n|n>MAX_BANK_MESH_IDS){
            return Err("original structure source identity budget exceeded".into());
        }
        let (index,proof)=self.pending.take().ok_or("actual pending structure proof vanished")?;
        self.mesh_ids.extend(row.meshes.iter().copied());
        self.rows.insert(index,StructureSource{proof,geometry:row});Ok(())
    }
    pub(crate) fn owns_scene(&self,id:AssetId<WorldAsset>)->bool{
        self.rows.values().any(|r|r.geometry.inventory.scene==id)
    }
    pub(crate) fn owns_mesh(&self,id:AssetId<Mesh>)->bool{self.mesh_ids.contains(&id)}
    pub(crate) fn finish(self,world:&World)->Result<VerifiedOriginalStructureEnvelopes,String>{
        reviewed_native_motion()?;checked_bank(world,&self.root,self.bank_tag)?;
        if self.pending.is_some()||self.rows.len()!=STRUCTURE_SOURCE_COUNT||self.next().is_some(){
            return Err("all actual original structure sources required before publication".into());
        }
        let mut families:BTreeMap<&'static str,StructureFamilyEnvelope>=BTreeMap::new();let mut scenes=BTreeSet::new();
        for (index,row) in &self.rows{
            if !row.proof.unchanged()||!scenes.insert(row.geometry.inventory.scene){return Err("original structure source proof stale".into());}
            let p=PINS[*index];
            // The new housing skin is generated in actual rigid root metres
            // from original visible triangles. Include the complete cold
            // lift even for currently bare local/far building marks. The
            // Normal Base is not a DecorAnchor and has no such generated skin.
            let native_radius=if p.model=="normal-original-base"{row.geometry.native_pivot_radius_m}
                else{(row.geometry.native_pivot_radius_m+ICE_SKIN_MAX_MODEL_M).next_up()};
            let one=StructureFamilyEnvelope{original:row.geometry.envelope,native_radius,
                authored_animation_present:row.geometry.inventory.authored_animation_nodes>0};
            families.entry(p.model).and_modify(|f|*f=f.union(one)).or_insert(one);
        }
        if families.len()!=STRUCTURE_MODEL_COUNT+1||scenes.len()!=STRUCTURE_SOURCE_COUNT{
            return Err("actual original structure family union incomplete".into());
        }
        Ok(VerifiedOriginalStructureEnvelopes{root:self.root,bank_tag:self.bank_tag,rows:self.rows,families,scenes,
            mesh_ids:self.mesh_ids,valid:true})
    }
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct StructureFamilyEnvelope{
    original:OriginalStaticEnvelope,native_radius:f64,authored_animation_present:bool,
}
impl StructureFamilyEnvelope{
    fn union(self,b:Self)->Self{
        Self{original:self.original.union(b.original),native_radius:self.native_radius.max(b.native_radius),
            authored_animation_present:self.authored_animation_present||b.authored_animation_present}
    }
    pub(crate) fn original(self)->OriginalStaticEnvelope{self.original}
    pub(crate) fn native_radius(self)->f64{self.native_radius}
    pub(crate) fn authored_animation_present(self)->bool{self.authored_animation_present}
}
/// Actual immutable selected original geometry sources. No local scene or
/// per-peer hit proof. All families use the source union, including base/
/// frost and hidden geometry. A live unknown movement/animation/source
/// remains unavailable irrespective of the conservative envelope.
#[derive(Resource)]
pub(crate) struct VerifiedOriginalStructureEnvelopes{
    root:PathBuf,bank_tag:u64,rows:BTreeMap<usize,StructureSource>,
    families:BTreeMap<&'static str,StructureFamilyEnvelope>,scenes:BTreeSet<AssetId<WorldAsset>>,
    mesh_ids:BTreeSet<AssetId<Mesh>>,valid:bool,
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) enum OriginalStructureIdentity{Village(PlacementId),NormalBase}
/// A body-space exclusion sphere (not a collider or ray-hit distance).
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct OriginalPlacedStructureEnvelope{
    identity:OriginalStructureIdentity,center:DVec3,radius_m:f64,authored_animation_present:bool,
}
impl OriginalPlacedStructureEnvelope{
    pub(crate) fn identity(self)->OriginalStructureIdentity{self.identity}
    pub(crate) fn center(self)->DVec3{self.center}
    pub(crate) fn radius_m(self)->f64{self.radius_m}
    pub(crate) fn authored_animation_present(self)->bool{self.authored_animation_present}
    fn new(identity:OriginalStructureIdentity,frame:BuildingFrame,model:StructureFamilyEnvelope,
        approach_radius:f64)->Option<Self>{
        // Actual normal/settlement frames are rigid orthonormal; reject a
        // foreign malformed source before treating a radius as an envelope.
        let axes=[frame.right,frame.up,frame.back];
        if !frame.origin.is_finite()||axes.into_iter().any(|a|!a.is_finite()||(a.length_squared()-1.).abs()>1e-8)
            ||axes[0].dot(axes[1]).abs()>1e-8||axes[0].dot(axes[2]).abs()>1e-8||axes[1].dot(axes[2]).abs()>1e-8{
            return None;
        }
        let radius_m=(model.native_radius.max(approach_radius)*TRS_ROUND_FACTOR+TRS_ROUND_ABS_M).next_up();
        (radius_m.is_finite()&&radius_m>0.&&radius_m<=MAX_MODEL_RADIUS_M).then_some(Self{
            identity,center:frame.origin,radius_m,authored_animation_present:model.authored_animation_present})
    }
}
impl VerifiedOriginalStructureEnvelopes{
    pub(crate) fn matches_bank(&self,world:&World)->bool{
        self.valid&&reviewed_native_motion().is_ok()&&checked_bank(world,&self.root,self.bank_tag).is_ok()
    }
    pub(crate) fn family(&self,world:&World,model:&str)->Option<StructureFamilyEnvelope>{
        self.matches_bank(world).then_some(())?;
        let (name,family)=self.families.get_key_value(model)?;
        PINS.iter().enumerate().filter(|(_,p)|p.model==*name)
            .all(|(i,_)|self.rows.get(&i).is_some_and(|r|r.proof.unchanged()))
            .then_some(*family)
    }
    pub(crate) fn source(&self,world:&World,path:&str)->Option<(OriginalStaticEnvelope,OriginalNatureSourceInventory)>{
        self.matches_bank(world).then_some(())?;
        let index=PINS.iter().position(|p|p.path==path)?;
        let row=self.rows.get(&index)?;
        row.proof.unchanged().then_some((row.geometry.envelope,row.geometry.inventory))
    }
    /// Actual generated SolidBlocker approach steps are from the same
    /// canonical WorldSupport building in the renderer; use full cuboid
    /// corners, not a guessed footprint or unverified road width.
    pub(crate) fn village(&self,world:&World,b:&SupportedBuilding)->Option<OriginalPlacedStructureEnvelope>{
        if b.approach.len()>MAX_APPROACH_STEPS{return None;}
        let model=self.family(world,b.model)?;
        let mut r=0f64;
        for step in &b.approach{
            let [x0,x1,y0,y1,z0,z1]=step.bounds;
            if !step.bounds.into_iter().all(f64::is_finite)||x0>x1||y0>y1||z0>z1{return None;}
            for x in [x0,x1]{for y in [y0,y1]{for z in [z0,z1]{
                r=r.max(upper_norm(DVec3::new(x,y,z))?);
            }}}
        }
        OriginalPlacedStructureEnvelope::new(OriginalStructureIdentity::Village(b.id),b.frame,model,r)
    }
    /// Same actual selected original Base GLB contains the deck/ramp and
    /// original cloth/contact primitives, all under the selected plan.
    /// No workshop/hangar/paid additions are part of this source.
    pub(crate) fn normal_base(&self,world:&World,terrain:&ForestTerrain,layout:&ForestLayout,
        plan:&NormalHomebasePlan,selected_plan:&[u8])->Option<OriginalPlacedStructureEnvelope>{
        if !plan.matches(terrain,layout)||plan.frozen_selection_bytes().as_slice()!=selected_plan{return None;}
        let model=self.family(world,"normal-original-base")?;
        OriginalPlacedStructureEnvelope::new(OriginalStructureIdentity::NormalBase,plan.base().frame,model,0.)
    }
    /// Complete original source-extent cap, excludes actual later generated
    /// approach placements; the patch builder must carry their actual
    /// canonical corners before admitting a whole corridor.
    pub(crate) fn max_native_source_radius(&self,world:&World)->Option<f64>{
        if !self.matches_bank(world)||self.rows.values().any(|r|!r.proof.unchanged()){return None;}
        self.families.values().map(|f|f.native_radius).reduce(f64::max)
    }
    pub(crate) fn owns_scene(&self,id:AssetId<WorldAsset>)->bool{self.scenes.contains(&id)}
    pub(crate) fn owns_mesh(&self,id:AssetId<Mesh>)->bool{self.mesh_ids.contains(&id)}
    pub(crate) fn invalidate(&mut self){self.valid=false;}
}
