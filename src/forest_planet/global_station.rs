//! E268/E129/E130 selected original paid station read/geometry contract for
//! ForestSurfaceV1. No legacy PlanetGrid/VolumeRound, wallet, second station
//! owner or automatic purchase. The shared external ledger consumes the
//! opaque same-frame admitted terms once. A real native prepared publication
//! must be bound before any live paid operation is enabled.
use crate::{preview_world_support::{BuildingFrame,NormalHomebasePlan,NormalWorkshopSide,NormalHangarSide,
    NormalStationWing,StationContactSolid,StationPhysicalGeometry,PreparedNormalStationSupport},
    global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank,
    layout::ForestLayout,terrain::ForestTerrain,replica::WorldIdentity,thaw::{FrostFace,FrostSurface,FrostTileKey,FINE_FACE_RESOLUTION}};
use bevy::math::DVec3;
use serde::{Deserialize,Serialize};
use std::{collections::{BTreeMap,BTreeSet},path::Path,sync::Arc};
const REFERENCE:&str=include_str!("../../docs/abnahme/E129-E130-station-authoring.toml");
const TOL:f64=0.02;
const MAX_COLLIDER_TRIANGLES:usize=50_000;
const MAX_CLEAR_TILES:u64=512*1024;
const CLEAR_TILE_BUDGET:u32=1024;

#[derive(Clone,Copy,Debug,Eq,PartialEq,Ord,PartialOrd,Serialize,Deserialize)]
pub(crate) enum StationStage{Base,Workshop,Hangar}
impl StationStage{
    pub(crate) fn predecessor(self)->Option<Self>{match self{Self::Base=>None,Self::Workshop=>Some(Self::Base),Self::Hangar=>Some(Self::Workshop)}}
    /// Immutable paid wing closure, ordered by true prerequisite. Base has
    /// no paid original station footprint; Hangar always includes Workshop.
    pub(crate) fn paid_wings(self)->&'static [Self]{match self{
        Self::Base=>&[],Self::Workshop=>&[Self::Workshop],Self::Hangar=>&[Self::Workshop,Self::Hangar],
    }}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct StationAssetPin {pub path:&'static str,pub bytes:u64,pub fnv64:u64,pub git_blob:&'static str}
fn chosen_pins(plan:&NormalHomebasePlan)->[StationAssetPin;2]{
    let workshop=match plan.yard().workshop(){
        NormalWorkshopSide::Left=>StationAssetPin{path:plan.yard().workshop().asset_path(),bytes:6_171_200,fnv64:0x24a840f642fb782e,git_blob:"297ca66001daecc5b2c83021e3ce422c031347ff"},
        NormalWorkshopSide::Right=>StationAssetPin{path:plan.yard().workshop().asset_path(),bytes:6_171_100,fnv64:0xe5efb902aca8ec42,git_blob:"e4aa63914fc16d673f8294d978af8adf777f9d17"}};
    let hangar=match plan.yard().hangar(){
        NormalHangarSide::Left=>StationAssetPin{path:plan.yard().hangar().asset_path(),bytes:4_088_368,fnv64:0xcd9f4f650a906e0a,git_blob:"10a4489e7238ad6694a74dc4e1afeb72f4c17e1d"},
        NormalHangarSide::Right=>StationAssetPin{path:plan.yard().hangar().asset_path(),bytes:4_088_232,fnv64:0x88faa2effe7828a9,git_blob:"988d5bb3567530d01820e0452bcddc6dc7120519"}};
    [workshop,hangar]
}
#[derive(Clone,Copy,Debug,PartialEq,Serialize,Deserialize)]
struct BoundsWire {min_xyz_m:[f64;3],max_xyz_m:[f64;3]}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct StationBounds {pub min:DVec3,pub max:DVec3}
impl StationBounds {
    fn from_wire(w:BoundsWire)->Result<Self,String>{let x=Self{min:DVec3::from_array(w.min_xyz_m),max:DVec3::from_array(w.max_xyz_m)};
        if !x.valid(){return Err("invalid actual station measured bounds".into());}Ok(x)}
    pub(crate) fn valid(self)->bool{self.min.is_finite()&&self.max.is_finite()&&self.min.cmplt(self.max).all()&&self.min.abs().max(self.max.abs()).max_element()<100.}
    pub(crate) fn center(self)->DVec3{(self.min+self.max)*0.5}
    pub(crate) fn half(self)->DVec3{(self.max-self.min)*0.5}
    pub(crate) fn overlaps(self,b:Self)->bool{(self.min+DVec3::splat(TOL)).cmplt(b.max).all()&&(self.max-DVec3::splat(TOL)).cmpgt(b.min).all()}
    pub(crate) fn contains_body(self,foot:DVec3,r:f64,h:f64)->bool{
        let d=(foot.x-self.min.x).min(self.max.x-foot.x);let z=(foot.z-self.min.z).min(self.max.z-foot.z);
        let dx=(-d).max(0.);let dz=(-z).max(0.);
        dx*dx+dz*dz<=r*r&&foot.y+h>self.min.y&&foot.y<self.max.y
    }
    fn union(self,b:Self)->Self{Self{min:self.min.min(b.min),max:self.max.max(b.max)}}
}
#[derive(Clone,Debug,Serialize,Deserialize)]
struct ColliderWire {name:String,corners_xyz_m:[[f64;3];8],enclosed_volume_m3:f64,allowed_volume_error_m3:f64,bounds:BoundsWire}
#[derive(Clone,Debug,Serialize,Deserialize)]
struct JointWire {name:String,low_anchor:String,upper_anchor:String,low_xyz_m:[f64;3],upper_xyz_m:[f64;3],
    axis_delta_xyz_m:[f64;3],axis_distance_m:f64,movement_envelope:BoundsWire}
#[derive(Clone,Debug,Serialize,Deserialize)]
struct ModelWire {asset_path:String,marker_translations_xyz_m:BTreeMap<String,[f64;3]>,measured_zones:BTreeMap<String,BoundsWire>,
    colliders:Vec<ColliderWire>,moving_joints:Vec<JointWire>,details:BTreeMap<String,f64>}
#[derive(Deserialize)]
struct ReferenceWire {schema_version:u32,model_assets:Vec<ModelWire>}
#[derive(Deserialize)]
struct CampaignWire {kampagne:CampaignStation}
#[derive(Deserialize)]
struct CampaignStation {profil_id:String,station:PriceWire}
#[derive(Deserialize)]
struct PriceWire {werkstatt_preis:f64,hangar_preis:f64}

/// One measured closed physical COL body. The eight source corners give
/// lower/upper linear y(z), including the real sloping workshop ramp.
/// Reference volumes never become active colliders until the actual
/// imported triangles pass the exact manifold/volume/position checks.
#[derive(Clone,Debug)]
pub(crate) struct StationSolid {name:String,bounds:StationBounds,corners:[DVec3;8],bottom:[f64;2],top:[f64;2],volume:f64,volume_error:f64}
impl StationSolid {
    fn from_wire(w:&ColliderWire)->Result<Self,String>{
        let b=StationBounds::from_wire(w.bounds)?;let c=w.corners_xyz_m.map(DVec3::from_array);
        if !w.name.starts_with("COL_")||!w.enclosed_volume_m3.is_finite()||w.enclosed_volume_m3<=0.
            ||!w.allowed_volume_error_m3.is_finite()||(w.allowed_volume_error_m3-(w.enclosed_volume_m3*0.03+0.001)).abs()>1e-8
            ||c.iter().any(|v|!v.is_finite()||v.cmplt(b.min-DVec3::splat(1e-8)).any()||v.cmpgt(b.max+DVec3::splat(1e-8)).any()){
            return Err("invalid measured station COL reference".into());
        }
        let mut bottom=[f64::INFINITY;2];let mut top=[f64::NEG_INFINITY;2];
        for (i,z) in [b.min.z,b.max.z].into_iter().enumerate(){
            for x in [b.min.x,b.max.x]{
                let mut ys:Vec<_>=c.iter().filter(|v|(v.x-x).abs()<1e-7&&(v.z-z).abs()<1e-7).map(|p|p.y).collect();
                if ys.len()!=2{return Err("station COL lacks true 8 corners".into());}ys.sort_by(f64::total_cmp);
                if bottom[i].is_finite()&&((bottom[i]-ys[0]).abs()>1e-7||(top[i]-ys[1]).abs()>1e-7){return Err("non-planar station COL ramp reference".into());}
                bottom[i]=ys[0];top[i]=ys[1];
            }
            if top[i]<=bottom[i]{return Err("empty station COL reference".into());}
        }
        let geometry=(b.max.x-b.min.x)*(b.max.z-b.min.z)*((top[0]-bottom[0]+top[1]-bottom[1])*0.5);
        if (geometry-w.enclosed_volume_m3).abs()>1e-7*geometry.max(1.){return Err("station COL reference volume differs".into());}
        Ok(Self{name:w.name.clone(),bounds:b,corners:c,bottom,top,volume:w.enclosed_volume_m3,volume_error:w.allowed_volume_error_m3})
    }
    pub(crate) fn name(&self)->&str{&self.name}
    pub(crate) fn bounds(&self)->StationBounds{self.bounds}
    pub(crate) fn bottom_y(&self,z:f64)->f64{self.at(z,self.bottom)}
    pub(crate) fn top_y(&self,z:f64)->f64{self.at(z,self.top)}
    fn at(&self,z:f64,values:[f64;2])->f64{let t=((z-self.bounds.min.z)/(self.bounds.max.z-self.bounds.min.z)).clamp(0.,1.);values[0]+(values[1]-values[0])*t}
    fn verify_triangles(&self,triangles:&[[DVec3;3]])->Result<(),String>{
        if !(12..=MAX_COLLIDER_TRIANGLES).contains(&triangles.len()){return Err(format!("{} invalid collider triangle count",self.name));}
        let mut seen=[false;8];let mut edges=BTreeMap::<([i64;3],[i64;3]),(u32,i32)>::new();let mut volume=0.;let origin=self.bounds.center();
        let key=|v:DVec3|(v*1000.).round().as_i64vec3().to_array();
        for tri in triangles{
            for &p in tri{
                if !p.is_finite()||p.x<self.bounds.min.x-TOL||p.x>self.bounds.max.x+TOL||p.z<self.bounds.min.z-TOL||p.z>self.bounds.max.z+TOL
                    ||p.y<self.at(p.z,self.bottom)-TOL||p.y>self.at(p.z,self.top)+TOL{return Err(format!("{} actual vertices exceed collider shape",self.name));}
                for (i,c) in self.corners.iter().enumerate(){seen[i]|=p.distance(*c)<TOL;}
            }
            let [a,b,c]=*tri;let k=[key(a),key(b),key(c)];
            if k[0]==k[1]||k[1]==k[2]||k[2]==k[0]||(b-a).cross(c-a).length_squared()<=1e-14{return Err(format!("{} degenerate collider face",self.name));}
            for (u,v) in [(k[0],k[1]),(k[1],k[2]),(k[2],k[0])]{let e=edges.entry((u.min(v),u.max(v))).or_default();e.0+=1;e.1+=if u<v{1}else{-1};}
            volume+=(a-origin).dot((b-origin).cross(c-origin))/6.;
        }
        if !seen.into_iter().all(|v|v)||edges.values().any(|&(n,orientation)|n!=2||orientation!=0)
            ||!volume.is_finite()||(volume.abs()-self.volume).abs()>self.volume_error{
            return Err(format!("{} actual mesh not closed oriented exact volume",self.name));
        }Ok(())
    }
}
#[derive(Clone,Debug)]
pub(crate) struct StationJoint {pub name:String,pub low:DVec3,pub high:DVec3,pub delta:DVec3,pub sweep:StationBounds}
#[derive(Clone,Debug)]
pub(crate) struct StationReference {target:StationStage,pin:StationAssetPin,anchors:BTreeMap<String,DVec3>,zones:BTreeMap<String,StationBounds>,
    solids:Vec<StationSolid>,joints:Vec<StationJoint>,details:BTreeMap<String,f64>,frost_bounds:StationBounds,identity:Vec<u8>}
impl StationReference {
    fn build(target:StationStage,pin:StationAssetPin,w:&ModelWire)->Result<Self,String>{
        let expected=match target{StationStage::Workshop=>(38,8,2),StationStage::Hangar=>(61,9,3),StationStage::Base=>return Err("invalid paid station target".into())};
        if (w.marker_translations_xyz_m.len(),w.colliders.len(),w.moving_joints.len())!=expected{return Err("incomplete original measured station contract".into());}
        let anchors:BTreeMap<_,_>=w.marker_translations_xyz_m.iter().map(|(k,p)|(k.clone(),DVec3::from_array(*p))).collect();
        if anchors.values().any(|p|!p.is_finite()||p.abs().max_element()>100.){return Err("invalid measured station marker".into());}
        let zones:BTreeMap<_,_>=w.measured_zones.iter().map(|(k,b)|Ok((k.clone(),StationBounds::from_wire(*b)?))).collect::<Result<_,String>>()?;
        let solids=w.colliders.iter().map(StationSolid::from_wire).collect::<Result<Vec<_>,_>>()?;
        let mut names=BTreeSet::new();if solids.iter().any(|c|!names.insert(c.name.clone())){return Err("duplicate actual station COL reference".into());}
        let joints=w.moving_joints.iter().map(|j|{
            let low=DVec3::from_array(j.low_xyz_m);let high=DVec3::from_array(j.upper_xyz_m);let delta=DVec3::from_array(j.axis_delta_xyz_m);
            if !low.is_finite()||!high.is_finite()||!delta.is_finite()||!j.axis_distance_m.is_finite()||j.axis_distance_m<=0.
                ||(high-low-delta).length()>1e-7||(delta.length()-j.axis_distance_m).abs()>1e-7
                ||anchors.get(&j.low_anchor)!=Some(&low)||anchors.get(&j.upper_anchor)!=Some(&high){return Err("invalid actual station joint markers".into());}
            Ok(StationJoint{name:j.name.clone(),low,high,delta,sweep:StationBounds::from_wire(j.movement_envelope)?})
        }).collect::<Result<Vec<_>,String>>()?;
        names.clear();if joints.iter().any(|j|!names.insert(j.name.clone())){return Err("duplicate actual station joint".into());}
        // Do not demand melting the existing solid base under the joining
        // reference plate. Actual new wing ground starts at its side 6.7m;
        // join zone still participates in real occupancy/sweep checks.
        let mut frost_bounds=solids.iter().map(|s|s.bounds).chain(zones.iter().filter(|(k,_)|k.as_str()!="Zone_Join").map(|(_,b)|*b))
            .reduce(StationBounds::union).ok_or("station frost footprint missing")?;
        if frost_bounds.center().x<0.{frost_bounds.max.x=frost_bounds.max.x.min(-6.7);}else{frost_bounds.min.x=frost_bounds.min.x.max(6.7);}
        if !frost_bounds.valid(){return Err("invalid station new grounded footprint".into());}
        if w.details.is_empty()||w.details.values().any(|v|!v.is_finite()){return Err("invalid measured station geometry details".into());}
        let identity=postcard::to_stdvec(w).map_err(|e|e.to_string())?;if identity.len()>64*1024{return Err("station reference bound exceeded".into());}
        Ok(Self{target,pin,anchors,zones,solids,joints,details:w.details.clone(),frost_bounds,identity})
    }
    pub(crate) fn target(&self)->StationStage{self.target}
    pub(crate) fn asset(&self)->StationAssetPin{self.pin}
    pub(crate) fn markers(&self)->&BTreeMap<String,DVec3>{&self.anchors}
    pub(crate) fn solids(&self)->&[StationSolid]{&self.solids}
    pub(crate) fn joints(&self)->&[StationJoint]{&self.joints}
    pub(crate) fn zones(&self)->&BTreeMap<String,StationBounds>{&self.zones}
    pub(crate) fn detail(&self,key:&str)->Option<f64>{self.details.get(key).copied()}
    pub(crate) fn safety_bounds(&self)->impl Iterator<Item=StationBounds>+'_ {self.solids.iter().map(|s|s.bounds).chain(self.zones.values().copied())}
    pub(crate) fn ground_bounds(&self)->StationBounds{self.frost_bounds}
}
#[derive(Clone,Debug)]
pub(crate) struct FrozenStationSelection {plan:Vec<u8>,profile:String,research_identity:Vec<u8>,prices:[f64;2],refs:[Arc<StationReference>;2],
    fleet_model_tag:u64,fleet_model_terms:Vec<u8>,identity:Vec<u8>,proof_owner:Arc<()>}
impl FrozenStationSelection {
    /// `campaign_toml` must be the same actual selected frozen campaign
    /// profile as the live paid Engineering research owner, not a local UI
    /// price suggestion. Only two historical actual station prices are used.
    /// Real Engineering/Fleet in this selected Solo profile additionally
    /// requires the actual verified 15 original GLB inventory and hull
    /// recipe, not just the frozen vehicle balance table or a numeric tag.
    pub(crate) fn for_plan(plan:&NormalHomebasePlan,campaign_toml:&str,asset_root:&Path,bank:&VerifiedHdFleetModelBank)->Result<Self,String>{
        let (fleet_model_tag,fleet_model_terms)=verified_fleet_terms(asset_root,bank)?;
        let c:CampaignWire=toml::from_str(campaign_toml).map_err(|e|e.to_string())?;
        let actual_research=crate::global_research::FrozenResearchProfile::from_toml(campaign_toml)?;
        let research_identity=actual_research.frozen_identity_bytes()?;
        let profile=c.kampagne.profil_id;let prices=[c.kampagne.station.werkstatt_preis,c.kampagne.station.hangar_preis];
        if profile.is_empty()||profile.len()>64||actual_research.id()!=profile.as_str()||prices.iter().any(|p|!p.is_finite()||*p<=0.){return Err("invalid actual frozen station price profile".into());}
        let ref_file:ReferenceWire=toml::from_str(REFERENCE).map_err(|e|e.to_string())?;
        if ref_file.schema_version!=1||ref_file.model_assets.len()!=6{return Err("unexpected original station authoring edition".into());}
        let pins=chosen_pins(plan);let mut refs=Vec::new();
        for (target,pin) in [StationStage::Workshop,StationStage::Hangar].into_iter().zip(pins){
            let filename=pin.path.rsplit('/').next().ok_or("missing original station filename")?.replace("_lod0.glb",".glb");
            let exact=format!("models/home_base/{filename}");let mut rows=ref_file.model_assets.iter().filter(|r|r.asset_path==exact);
            let row=rows.next().ok_or("actual selected side authoring missing")?;if rows.next().is_some(){return Err("duplicate actual side authoring reference".into());}
            refs.push(Arc::new(StationReference::build(target,pin,row)?));
        }
        let refs:[Arc<StationReference>;2]=refs.try_into().map_err(|_|"station reference count changed")?;
        let plan=plan.frozen_selection_bytes();
        // This V5 profile has not been live-selectable before. Explicit new
        // immutable domain: no old unpinned station save is reinterpreted,
        // and existing absent-station V3/V4 identities/bytes are unchanged.
        let identity=postcard::to_stdvec(&("forest-original-paid-station-hd-fleet-v2",plan.as_slice(),profile.as_str(),research_identity.as_slice(),prices.map(f64::to_bits),
            fleet_model_tag,fleet_model_terms.as_slice(),
            [(pins[0].path,pins[0].bytes,pins[0].fnv64,pins[0].git_blob,refs[0].identity.as_slice()),
             (pins[1].path,pins[1].bytes,pins[1].fnv64,pins[1].git_blob,refs[1].identity.as_slice())])).map_err(|e|e.to_string())?;
        if identity.len()>128*1024{return Err("frozen station terms bound exceeded".into());}
        Ok(Self{plan,profile,research_identity,prices,refs,fleet_model_tag,fleet_model_terms,identity,proof_owner:Arc::new(())})
    }
    pub(crate) fn matches_plan(&self,plan:&NormalHomebasePlan)->bool{self.plan==plan.frozen_selection_bytes()}
    pub(crate) fn matches_plan_bytes(&self,actual:&[u8])->bool{self.plan.as_slice()==actual}
    pub(crate) fn matches_frozen_research(&self,actual:&[u8])->bool{self.research_identity.as_slice()==actual}
    pub(crate) fn profile_id(&self)->&str{&self.profile}
    pub(crate) fn matches_research(&self,research:&crate::global_research::GlobalResearch)->Result<bool,String>{
        Ok(research.frozen_identity_bytes()?==self.research_identity)
    }
    pub(crate) fn frozen_bytes(&self)->&[u8]{&self.identity}
    pub(crate) fn fleet_model_tag(&self)->u64{self.fleet_model_tag}
    pub(crate) fn fleet_model_terms(&self)->&[u8]{&self.fleet_model_terms}
    pub(crate) fn matches_verified_fleet_bank(&self,asset_root:&Path,bank:&VerifiedHdFleetModelBank)->bool{
        verified_fleet_terms(asset_root,bank).is_ok_and(|(tag,terms)|tag==self.fleet_model_tag&&terms==self.fleet_model_terms)
    }
    pub(crate) fn price(&self,target:StationStage)->Option<f64>{match target{StationStage::Base=>None,StationStage::Workshop=>Some(self.prices[0]),StationStage::Hangar=>Some(self.prices[1])}}
    pub(crate) fn reference(&self,target:StationStage)->Option<&StationReference>{match target{StationStage::Base=>None,StationStage::Workshop=>Some(&self.refs[0]),StationStage::Hangar=>Some(&self.refs[1])}}
}
/// Actual successful bank verification with every current original file
/// stamp still unchanged. No caller-supplied path list or fabricated digest.
fn verified_fleet_terms(asset_root:&Path,bank:&VerifiedHdFleetModelBank)->Result<(u64,Vec<u8>),String>{
    if !bank.matches_root(asset_root){return Err("actual selected HD Fleet asset root differs".into());}
    let tag=bank.profile_tag().filter(|v|*v!=0).ok_or("actual HD Fleet bank not verified")?;
    let terms=bank.frozen_bytes().filter(|b|!b.is_empty()&&b.len()<=16*1024).ok_or("actual HD Fleet frozen model terms missing")?;
    for tier in 0..5{for lod in 0..3u8{
        let path=VerifiedHdFleetModelBank::model_path(tier,lod).ok_or("actual HD Fleet original pin missing")?;
        if !bank.unchanged_file(Path::new(path)){return Err("actual HD Fleet original file changed before station profile selection".into());}
    }}
    Ok((tag,terms.to_vec()))
}
/// Raw actual imported source measurements only; no native bool "collider
/// ready" trusted. Collider triangles come from real Bevy mesh+indices.
pub(crate) struct StationImportMeasurement {pub asset:StationAssetPin,pub anchors:BTreeMap<String,DVec3>,
    pub triangles:BTreeMap<String,Vec<[DVec3;3]>>,pub joints:BTreeMap<String,StationBounds>,
    pub neutral_parts:Vec<(String,DVec3,DVec3)>,pub visible_meshes:usize,pub visible_top:f64}
#[derive(Clone)]
pub(crate) struct VerifiedStationGeometry {reference:Arc<StationReference>,physical:StationPhysicalGeometry}
impl VerifiedStationGeometry {
    pub(crate) fn verify(selection:&FrozenStationSelection,target:StationStage,actual:StationImportMeasurement)->Result<Self,String>{
        let reference=match target{StationStage::Workshop=>selection.refs[0].clone(),StationStage::Hangar=>selection.refs[1].clone(),StationStage::Base=>return Err("original paid stage missing".into())};
        if actual.asset!=reference.pin||actual.anchors.len()!=reference.anchors.len()||actual.triangles.len()!=reference.solids.len()
            ||actual.joints.len()!=reference.joints.len()||actual.visible_meshes<3||!actual.visible_top.is_finite(){return Err("incomplete actual selected station import".into());}
        for (name,expected) in &reference.anchors{if actual.anchors.get(name).is_none_or(|a|!a.is_finite()||a.distance(*expected)>TOL){return Err(format!("actual station marker changed: {name}"));}}
        for solid in &reference.solids{solid.verify_triangles(actual.triangles.get(&solid.name).ok_or("actual named station COL missing")?)?;}
        let roof=reference.solids.iter().find(|s|s.name=="COL_Roof").ok_or("original station roof collider missing")?;
        if actual.visible_top<roof.bounds.max.y-TOL{return Err("actual visible station roof geometry missing".into());}
        for j in &reference.joints{
            let b=*actual.joints.get(&j.name).ok_or("actual visible station joint meshes missing")?;if !b.valid(){return Err("actual invalid station moving assembly".into());}
            if j.name=="Joint_Lift"{
                let deck=reference.solids.iter().find(|s|s.name=="COL_Deck").ok_or("actual workshop deck reference missing")?;
                if !b.overlaps(j.sweep)||b.max.y>deck.bounds.max.y+TOL{return Err("actual workshop lift not flush in neutral".into());}
            }else if b.overlaps(j.sweep){return Err("actual station door not open in neutral".into());}
        }
        // Actual visible moving submeshes in the measured neutral pose are
        // collision envelopes too, not the sparse whole joint sweep. Their
        // aggregate must equal the exact independently accumulated visible
        // joint bounds above; a missing mesh cannot be hidden behind a quote.
        let mut measured=BTreeMap::<String,StationBounds>::new();
        for (joint,min,max) in &actual.neutral_parts{
            if !min.is_finite()||!max.is_finite()||!min.cmple(*max).all(){return Err("actual neutral joint mesh bounds invalid".into());}
            let part=StationBounds{min:*min,max:*max};
            measured.entry(joint.clone()).and_modify(|b|*b=b.union(part)).or_insert(part);
        }
        if measured!=actual.joints{return Err("actual neutral mesh parts do not close measured joint geometry".into());}
        let solids=reference.solids.iter().map(|s|StationContactSolid::from_verified_reference(s.name(),s.bounds.min,s.bounds.max,s.bottom,s.top))
            .collect::<Result<Vec<_>,String>>()?;
        let wing=match target{StationStage::Workshop=>NormalStationWing::Workshop,StationStage::Hangar=>NormalStationWing::Hangar,
            StationStage::Base=>return Err("original paid station stage missing".into())};
        let physical=StationPhysicalGeometry::from_verified_original(wing,reference.pin.path,reference.pin.fnv64,solids,actual.neutral_parts)?;
        Ok(Self{reference,physical})
    }
    pub(crate) fn target(&self)->StationStage{self.reference.target}
    pub(crate) fn reference(&self)->&StationReference{&self.reference}
    fn matches(&self,selection:&FrozenStationSelection,target:StationStage)->bool{selection.reference(target).is_some_and(|r|r.pin==self.reference.pin&&r.identity==self.reference.identity)}
    /// One actual shared analytic support/contact model. Do not retain a
    /// second floor/blocker implementation in the original importer.
    pub(crate) fn physical_support(&self)->StationPhysicalGeometry{self.physical.clone()}
    pub(crate) fn matches_loaded_original(&self,actual:&Self)->bool{
        self.reference.pin==actual.reference.pin&&self.reference.identity==actual.reference.identity
            &&self.physical.matches_loaded_original(&actual.physical)
    }
    pub(crate) fn floor_below(&self,frame:BuildingFrame,dir:DVec3,foot_radius:f64,max_step_m:f64)->Option<f64>{
        self.physical.floor_below(frame,dir,foot_radius,max_step_m)
    }
    pub(crate) fn blocks_body(&self,frame:BuildingFrame,foot:DVec3,radius_m:f64,height_m:f64)->bool{
        self.physical.blocks_sweep(frame,foot,foot,radius_m,height_m,0.)
    }
}


#[derive(Clone,Copy,Debug)]
struct FaceTileRect{face:FrostFace,x0:u32,x1:u32,y0:u32,y1:u32}
fn face_axes(face:FrostFace)->(DVec3,DVec3,DVec3){match face{
    FrostFace::PosX=>(DVec3::X,-DVec3::Z,DVec3::Y),FrostFace::NegX=>(-DVec3::X,DVec3::Z,DVec3::Y),
    FrostFace::PosY=>(DVec3::Y,DVec3::X,-DVec3::Z),FrostFace::NegY=>(-DVec3::Y,DVec3::X,DVec3::Z),
    FrostFace::PosZ=>(DVec3::Z,DVec3::X,DVec3::Y),FrostFace::NegZ=>(-DVec3::Z,-DVec3::X,DVec3::Y)}}
/// Clip the actual tangent-plane rectangular footprint against all cube
/// face halfspaces before projecting. Cross-face edges/corners cannot lose
/// retained snow, and no global raster/snapshot is expanded.
fn face_cover(frame:BuildingFrame,b:StationBounds,frost:&FrostSurface)->Result<(Vec<FaceTileRect>,u64),String>{
    let corners=[(b.min.x,b.min.z),(b.max.x,b.min.z),(b.max.x,b.max.z),(b.min.x,b.max.z)].map(|(x,z)|frame.to_body(DVec3::new(x,0.,z)));
    if corners.iter().any(|v|!v.is_finite()||v.length_squared()<=0.){return Err("invalid station frost footprint frame".into());}
    let resolution=frost.face_resolution();let edge=frost.tile_edge();
    if resolution==0||edge==0{return Err("invalid actual frost tile profile".into());}
    let cell=|v:f64|(((v.clamp(-1.,1.)+1.)*0.5*resolution as f64).floor() as u32).min(resolution-1);
    let mut result=Vec::new();let mut total=0u64;
    for face in FrostFace::ALL{
        let (n,u,v)=face_axes(face);let mut polygon=corners.to_vec();
        for plane in [n+u,n-u,n+v,n-v]{
            if polygon.is_empty(){break;}
            let mut out=Vec::with_capacity(polygon.len()+2);
            let mut a=*polygon.last().unwrap();let mut da=a.dot(plane);
            for b in polygon.iter().copied(){
                let db=b.dot(plane);let ia=da>=-1e-9;let ib=db>=-1e-9;
                if ia!=ib{
                    let denom=da-db;if denom.abs()>1e-15{out.push(a.lerp(b,(da/denom).clamp(0.,1.)));}
                }
                if ib{out.push(b);}a=b;da=db;
            }polygon=out;
        }
        if polygon.is_empty(){continue;}
        let mut u0=f64::INFINITY;let mut u1=f64::NEG_INFINITY;let mut v0=f64::INFINITY;let mut v1=f64::NEG_INFINITY;
        for p in polygon{let d=p.dot(n);if !d.is_finite()||d<=0.{return Err("invalid actual station cube projection".into());}
            let a=p.dot(u)/d;let b=p.dot(v)/d;if !a.is_finite()||!b.is_finite(){return Err("nonfinite actual station cube footprint".into());}
            u0=u0.min(a);u1=u1.max(a);v0=v0.min(b);v1=v1.max(b);
        }
        // Conservative one-cell fringe includes shared edges. A whole
        // confirmed Clear tile is required, never a partial/sample estimate.
        let x0=cell(u0).saturating_sub(1)/edge;let x1=cell(u1).saturating_add(1).min(resolution-1)/edge;
        let y0=cell(v0).saturating_sub(1)/edge;let y1=cell(v1).saturating_add(1).min(resolution-1)/edge;
        let count=u64::from(x1-x0+1)*u64::from(y1-y0+1);
        total=total.checked_add(count).filter(|n|*n<=MAX_CLEAR_TILES).ok_or("actual station clearance tile bound exceeded")?;
        result.push(FaceTileRect{face,x0,x1,y0,y1});
    }
    if total==0{return Err("missing actual station frost footprint tiles".into());}Ok((result,total))
}
/// Exact saved station footprint on this *one* actual candidate frost.
/// Reuse precisely the live admission's conservative face/tile cover, but
/// no fake confirmed frame, previous scan prefix, whole-mask clone or
/// mutable owner. This is a bounded cold/save proof (<=512k tiles per wing),
/// not a per-render-frame task. Mixed, omitted or invalid tile fails closed.
/// Base never demands snow removal on its as-yet unpurchased side yards.
pub(crate) fn confirmed_station_footprint_clear(selection:&FrozenStationSelection,plan:&NormalHomebasePlan,
    terrain:&ForestTerrain,layout:&ForestLayout,stage:StationStage,frost:&FrostSurface)->Result<(),String>{
    let selected=terrain.selected_planet_recipe();
    let resolution=selected.map_or(FINE_FACE_RESOLUTION,|recipe|recipe.face_resolution());
    if !selection.matches_plan(plan)||!plan.matches(terrain,layout)
        ||frost.radius_m().to_bits()!=terrain.radius_m().to_bits()||frost.face_resolution()!=resolution
        ||selected.is_some()&&!frost.is_compact(){
        return Err("foreign saved station footprint/profile".into());
    }
    for &target in stage.paid_wings(){
        let reference=selection.reference(target).ok_or("saved paid original station footprint missing")?;
        let (rects,total)=face_cover(plan.base().frame,reference.frost_bounds,frost)?;
        let mut checked=0u64;
        for r in rects{for y in r.y0..=r.y1{for x in r.x0..=r.x1{
            let tile=FrostTileKey{face:r.face,x,y};
            if frost.tile_is_clear(tile)!=Some(true){return Err(format!("saved paid station {:?} retains frost at {:?}",target,tile));}
            checked=checked.checked_add(1).ok_or("saved station frost proof overflow")?;
        }}}
        if checked!=total{return Err("incomplete exact saved station footprint".into());}
    }
    Ok(())
}
/// Ephemeral per selected live world/target. On any session teardown/cold
/// restore discard the scan: prior world-source history cannot prove a new
/// mask. Within one real monotone thaw owner a confirmed clear tile cannot
/// refreeze. No new FrostSurface, full snapshot clone or per-frame map scan.
pub(crate) struct StationFrostScan {
    world:WorldIdentity,owner:Arc<()>,authority_lifetime:Arc<()>,target:StationStage,frost_addr:usize,radius:u64,resolution:u32,edge:u32,rects:Vec<FaceTileRect>,
    next_rect:usize,x:u32,y:u32,checked:u64,total:u64,last_source:Option<u64>,last_frame:Option<u64>,blocked:Option<(u64,FrostTileKey)>,
}
pub(crate) enum StationFrostRead{Checking{checked:u64,total:u64},RetainedSnow{tile:FrostTileKey,checked:u64,total:u64},Clear(ClearStationTiles)}
pub(crate) struct ClearStationTiles{world:WorldIdentity,owner:Arc<()>,authority_lifetime:Arc<()>,target:StationStage,source:u64,frost_addr:usize}
impl StationFrostScan {
    pub(crate) fn new(world:WorldIdentity,selection:&FrozenStationSelection,target:StationStage,authority_lifetime:&Arc<()>,plan:&NormalHomebasePlan,frost:&FrostSurface)->Result<Self,String>{
        if world.epoch==0||world.profile==0||!selection.matches_plan(plan){return Err("foreign station frost selection".into());}
        let b=selection.reference(target).ok_or("actual paid station footprint unavailable")?.frost_bounds;
        let (rects,total)=face_cover(plan.base().frame,b,frost)?;let first=rects[0];
        Ok(Self{world,owner:selection.proof_owner.clone(),authority_lifetime:authority_lifetime.clone(),target,frost_addr:std::ptr::from_ref(frost) as usize,
            radius:frost.radius_m().to_bits(),resolution:frost.face_resolution(),edge:frost.tile_edge(),
            rects,next_rect:0,x:first.x0,y:first.y0,checked:0,total,last_source:None,last_frame:None,blocked:None})
    }
    pub(crate) fn matches(&self,world:WorldIdentity,selection:&FrozenStationSelection,target:StationStage,authority_lifetime:&Arc<()>,frost:&FrostSurface)->bool{
        self.world==world&&self.target==target&&Arc::ptr_eq(&self.owner,&selection.proof_owner)
            &&Arc::ptr_eq(&self.authority_lifetime,authority_lifetime)&&self.frost_addr==std::ptr::from_ref(frost) as usize
    }
    fn current(&self)->Option<FrostTileKey>{let r=self.rects.get(self.next_rect)?;Some(FrostTileKey{face:r.face,x:self.x,y:self.y})}
    fn advance(&mut self){let r=self.rects[self.next_rect];self.checked+=1;
        if self.x<r.x1{self.x+=1;}else if self.y<r.y1{self.x=r.x0;self.y+=1;}else{
            self.next_rect+=1;if let Some(next)=self.rects.get(self.next_rect){self.x=next.x0;self.y=next.y0;}
        }
    }
    pub(crate) fn step(&mut self,world:WorldIdentity,source:u64,frame:u64,authority_lifetime:&Arc<()>,frost:&FrostSurface)->Result<StationFrostRead,String>{
        if self.world!=world||!Arc::ptr_eq(&self.authority_lifetime,authority_lifetime)||self.frost_addr!=std::ptr::from_ref(frost) as usize
            ||self.radius!=frost.radius_m().to_bits()||self.resolution!=frost.face_resolution()||self.edge!=frost.tile_edge()
            ||frame==0||self.last_frame.is_some_and(|last|frame<last)
            ||self.last_source.is_some_and(|last|source<last){return Err("foreign or rolled-back station frost witness".into());}
        self.last_source=Some(source);
        // Exactly one bounded budget per actual confirmed authority frame.
        if self.last_frame==Some(frame){return Ok(self.read(source,frost));}
        self.last_frame=Some(frame);
        if let Some((_,tile))=self.blocked.filter(|(s,_)|*s==source){
            return Ok(StationFrostRead::RetainedSnow{tile,checked:self.checked,total:self.total});}
        self.blocked=None;
        for _ in 0..CLEAR_TILE_BUDGET{
            let Some(tile)=self.current()else{break;};
            match frost.tile_is_clear(tile){
                Some(true)=>self.advance(),Some(false)=>{self.blocked=Some((source,tile));return Ok(StationFrostRead::RetainedSnow{tile,checked:self.checked,total:self.total});}
                None=>return Err("station footprint contains invalid actual frost tile".into()),
            }
        }
        if self.current().is_none()&&self.checked!=self.total{return Err("incomplete actual station tile witness".into());}
        Ok(self.read(source,frost))
    }
    fn read(&self,source:u64,frost:&FrostSurface)->StationFrostRead{
        if self.checked==self.total&&self.current().is_none(){StationFrostRead::Clear(ClearStationTiles{world:self.world,owner:self.owner.clone(),authority_lifetime:self.authority_lifetime.clone(),target:self.target,source,frost_addr:std::ptr::from_ref(frost) as usize})}
        else if let Some((_,tile))=self.blocked{StationFrostRead::RetainedSnow{tile,checked:self.checked,total:self.total}}
        else{StationFrostRead::Checking{checked:self.checked,total:self.total}}
    }
}

/// Actual canonical paid owner read. None of the station geometry sources
/// creates independent ownership or balance. The tools-only Normal profile
/// has no such selected station capability.
pub(crate) trait StationAuthorityRead{
    /// Borrow the actual existing SharedExternalLedger.owner Arc. A fresh
    /// or detached-restored canonical owner creates a different Arc even
    /// if its WorldIdentity/source/frame and relocated Frost address match.
    /// Never manufacture a station-local epoch or derive from a number.
    fn authority_lifetime(&self)->&Arc<()>;
    fn world(&self)->WorldIdentity;
    fn source_sequence(&self)->u64;
    fn confirmed_frame(&self)->u64;
    fn selected_station_terms(&self)->Option<&[u8]>;
    fn paid_stage(&self)->StationStage;
    fn engineering_rank(&self)->u8;
    fn balance(&self)->f64;
    /// Real support/collision registration + atomic persistence consumer,
    /// not a UI enable bit. Until the actual shared owner implements both,
    /// the pure quote cannot mint a purchasable stage.
    fn support_and_checkpoint_ready(&self,target:StationStage)->bool;
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum StationQuoteStatus{
    AuthorityUnavailable,ForeignSelection,InvalidTarget,AlreadyOwned,MissingWorkshop,MissingEngineering,InsufficientFunds,
    AwaitingActualFrame,AwaitingBase,AwaitingAsset,AwaitingTerrainFit,RetainedSnow,CheckingSnow,Occupied,AwaitingSupportAndCheckpoint,Ready,
}
#[derive(Clone,Copy,Debug)]
pub(crate) struct StationQuoteRead{pub target:StationStage,pub current:Option<StationStage>,pub price:Option<f64>,pub status:StationQuoteStatus}
/// Private provenance of one *current* actual native terrain and occupancy
/// inspection after original geometry and exact canonical frost clearance.
/// Cannot be deserialized or reused across a later frame/world/selection.
pub(crate) struct StationSiteWitness{world:WorldIdentity,owner:Arc<()>,authority_lifetime:Arc<()>,target:StationStage,source:u64,frame:u64}
impl StationSiteWitness {
    /// Native selected scene adapter is the sole caller after checking real
    /// post/ramps/berths, authenticated actor, and full currently clear sweep
    /// and paid occupancy. This accepts the opaque actual geometry and frost
    /// proof, never a bool standing in for them.
    pub(crate) fn from_actual_scene(selection:&FrozenStationSelection,geometry:&VerifiedStationGeometry,frost:ClearStationTiles,
        actual_frost:&FrostSurface,authority_lifetime:&Arc<()>,world:WorldIdentity,source:u64,frame:u64)->Result<Self,String>{
        let target=geometry.target();
        if frame==0||world!=frost.world||source!=frost.source||target!=frost.target
            ||frost.frost_addr!=std::ptr::from_ref(actual_frost) as usize||!Arc::ptr_eq(&frost.authority_lifetime,authority_lifetime)
            ||!Arc::ptr_eq(&selection.proof_owner,&frost.owner)
            ||!geometry.matches(selection,target){return Err("foreign actual station geometry/frost/frame witness".into());}
        Ok(Self{world,owner:selection.proof_owner.clone(),authority_lifetime:authority_lifetime.clone(),target,source,frame})
    }
    fn matches(&self,selection:&FrozenStationSelection,target:StationStage,actual:&dyn StationAuthorityRead)->bool{
        Arc::ptr_eq(&self.owner,&selection.proof_owner)&&Arc::ptr_eq(&self.authority_lifetime,actual.authority_lifetime())
            &&self.target==target&&self.world==actual.world()&&self.source==actual.source_sequence()&&self.frame==actual.confirmed_frame()&&self.frame>0
    }
}
pub(crate) fn quote_station(selection:&FrozenStationSelection,target:StationStage,actual:Option<&dyn StationAuthorityRead>,
    witness:Option<&StationSiteWitness>,physical_status:StationQuoteStatus)->StationQuoteRead{
    let price=selection.price(target);let current=actual.map(|a|a.paid_stage());
    let status=if price.is_none(){StationQuoteStatus::InvalidTarget}
        else if let Some(a)=actual{
            if a.world().epoch==0||a.world().profile==0||a.selected_station_terms()!=Some(selection.frozen_bytes()){StationQuoteStatus::ForeignSelection}
            else if a.paid_stage()>=target{StationQuoteStatus::AlreadyOwned}
            else if target.predecessor()!=Some(a.paid_stage()){StationQuoteStatus::MissingWorkshop}
            else if target==StationStage::Workshop&&a.engineering_rank()<1{StationQuoteStatus::MissingEngineering}
            else if !a.balance().is_finite()||a.balance()<price.unwrap(){StationQuoteStatus::InsufficientFunds}
            else if a.confirmed_frame()==0{StationQuoteStatus::AwaitingActualFrame}
            else if witness.is_none_or(|w|!w.matches(selection,target,a)){
                if physical_status==StationQuoteStatus::Ready{StationQuoteStatus::AwaitingActualFrame}else{physical_status}
            }else if !a.support_and_checkpoint_ready(target){StationQuoteStatus::AwaitingSupportAndCheckpoint}
            else{StationQuoteStatus::Ready}
        }else{StationQuoteStatus::AuthorityUnavailable};
    StationQuoteRead{target,current,price,status}
}
/// One non-Clone current native admission witness. The actual owner must
/// allocate its shared external order, recheck this and consume it exactly
/// once before its one wallet debit + prepared stage publication. This
/// geometry module has NO payment or mutable ownership method.
pub(crate) struct StationPurchaseIntent{witness:StationSiteWitness,identity:Vec<u8>,price:f64}
pub(crate) struct StationAdmittedTerms{world:WorldIdentity,authority_lifetime:Arc<()>,source:u64,frame:u64,target:StationStage,euros:f64}
/// A real already-committed canonical wallet debit and append-only order.
/// Created only by the shared ledger. No checkout may release an independent
/// second payment or infer ownership from a visible station root.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct StationPurchaseReceipt{
    world:WorldIdentity,order:super::SharedOrderId,target:StationStage,
    source:u64,frame:u64,euros:f64,
}
impl StationPurchaseReceipt{
    pub(super) fn from_paid(world:WorldIdentity,order:super::SharedOrderId,target:StationStage,source:u64,frame:u64,euros:f64)->Self{
        Self{world,order,target,source,frame,euros}
    }
    pub(crate) fn world(self)->WorldIdentity{self.world}
    pub(crate) fn order(self)->super::SharedOrderId{self.order}
    pub(crate) fn target(self)->StationStage{self.target}
    pub(crate) fn source(self)->u64{self.source}
    pub(crate) fn frame(self)->u64{self.frame}
    pub(crate) fn euros(self)->f64{self.euros}
}
/// Exclusively prepared actual station publication: original hidden
/// root/geometry, physical support and current native occupancy must be
/// proven BEFORE debit. The actual preflight adapter owns the exclusive
/// prepared support and root publication guard. A bool/quote cannot mint
/// the permit. No registration/activation of this route in the central
/// session yet: the combined original Fleet+HD scene must bind it first.
pub(crate) struct PreparedStationPublication<'a>{
    owner:Arc<()>,authority_lifetime:Arc<()>,world:WorldIdentity,source:u64,frame:u64,target:StationStage,
    publish:Box<dyn FnOnce(StationPurchaseReceipt)+'a>,
}
impl<'a> PreparedStationPublication<'a>{
    /// Real native adapter only: a same-frame physical witness from the
    /// actual selected visible base/site, verified neutral original shape,
    /// and the exclusive prepared WorldSupport guard. The caller owns an
    /// already prevalidated hidden-root publication (no fallible work left).
    pub(crate) fn from_actual_prepared(selection:&FrozenStationSelection,witness:&StationSiteWitness,
        geometry:&VerifiedStationGeometry,actual:&dyn StationAuthorityRead,support:PreparedNormalStationSupport<'a>,
        publish_scene:impl FnOnce(StationPurchaseReceipt)+'a)->Result<Self,String>{
        let target=geometry.target();
        if actual.selected_station_terms()!=Some(selection.frozen_bytes())||!witness.matches(selection,target,actual)
            ||!geometry.matches(selection,target)||target.predecessor()!=Some(actual.paid_stage())
            ||actual.engineering_rank()<1{return Err("actual station prepared support/site/owner differs".into());}
        Ok(Self{owner:selection.proof_owner.clone(),authority_lifetime:witness.authority_lifetime.clone(),world:witness.world,
            source:witness.source,frame:witness.frame,target,publish:Box::new(move |receipt|{support.publish();publish_scene(receipt);})})
    }
    pub(crate) fn matches(&self,selection:&FrozenStationSelection,target:StationStage,actual:&dyn StationAuthorityRead)->bool{
        self.target==target&&self.world==actual.world()&&self.source==actual.source_sequence()
            &&self.frame==actual.confirmed_frame()&&self.frame>0
            &&Arc::ptr_eq(&self.owner,&selection.proof_owner)&&Arc::ptr_eq(&self.authority_lifetime,actual.authority_lifetime())
    }
    pub(crate) fn target(&self)->StationStage{self.target}
    pub(crate) fn publish(self,receipt:StationPurchaseReceipt){
        // Only the canonical successful debit creates this receipt; a
        // different frame/stage cannot release the prepared actual root.
        assert!(receipt.world()==self.world&&receipt.source()==self.source&&receipt.frame()==self.frame&&receipt.target()==self.target,
            "canonical station receipt differs from prepared publication");
        (self.publish)(receipt);
    }
}
impl StationAdmittedTerms{
    pub(crate) fn world(&self)->WorldIdentity{self.world}
    pub(crate) fn source(&self)->u64{self.source}
    pub(crate) fn frame(&self)->u64{self.frame}
    pub(crate) fn target(&self)->StationStage{self.target}
    pub(crate) fn euros(&self)->f64{self.euros}
    pub(crate) fn matches_lifetime(&self,actual:&Arc<()>)->bool{Arc::ptr_eq(&self.authority_lifetime,actual)}
}
impl StationPurchaseIntent{
    pub(crate) fn admit(selection:&FrozenStationSelection,target:StationStage,actual:&dyn StationAuthorityRead,witness:StationSiteWitness)->Result<Self,String>{
        let quote=quote_station(selection,target,Some(actual),Some(&witness),StationQuoteStatus::Ready);
        if quote.status!=StationQuoteStatus::Ready{return Err(format!("actual station admission denied: {:?}",quote.status));}
        Ok(Self{witness,identity:selection.frozen_bytes().to_vec(),price:quote.price.ok_or("actual station price missing")?})
    }
    pub(crate) fn confirm(self,selection:&FrozenStationSelection,actual:&dyn StationAuthorityRead)->Result<StationAdmittedTerms,String>{
        let quote=quote_station(selection,self.witness.target,Some(actual),Some(&self.witness),StationQuoteStatus::Ready);
        if self.identity.as_slice()!=selection.frozen_bytes()||quote.status!=StationQuoteStatus::Ready||quote.price.map(f64::to_bits)!=Some(self.price.to_bits()){
            return Err("stale actual station admission before shared debit".into());
        }
        Ok(StationAdmittedTerms{world:self.witness.world,authority_lifetime:self.witness.authority_lifetime,
            source:self.witness.source,frame:self.witness.frame,target:self.witness.target,euros:self.price})
    }
}
