//! E268 isolated original tracked robot support-plane preparation. No
//! integration, new collision owner, terrain modification, or save change.
//! The native owner must bind these original terms/bytes before using it.
use crate::{global_automation::RobotKind,preview_streaming_mesh::LocalFrame,
    terrain::{ForestTerrain,WaterKind},thaw::FrostSurface};
use bevy::math::DVec3;
use serde::Deserialize;
use std::{fs,io::Read,path::Path};
use crate::global_vegetation_icicles::owner_tree_bank::VerifiedPinnedAsset;


const SHOES:usize=10;
const GEOMETRY_EPS_M:f64=1e-5; // measured f32/import-coordinate rounding only
const CONTACT_EPS_M:f64=0.001; // final support projection numerical tolerance
const BODY_PAD_M:f64=0.08; // existing native robot conservative body pad

/// The original existing running-gear terms. The old six `aufstand_m`
/// markers are retained as source/identity evidence, not treated as actual
/// load-bearing shoe corners. Forest dry-only policy is not relaxed by the
/// historical wetland/wading term.
#[derive(Clone,Copy,Debug,PartialEq,Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RobotSupportTerms{
    aufstand_m:[[f64;2];6],stufe_m:f64,neigung_grad:f64,unebenheit_m:f64,
    waten_m:f64,schwebend:bool,abstand_m:f64,modell_breite_m:f64,
}
#[derive(Clone,Debug,PartialEq,Deserialize)]
pub(crate) struct FrozenRobotSupportTerms{kleiner_roboter:RobotSupportTerms,grosser_roboter:RobotSupportTerms}
impl FrozenRobotSupportTerms{
    pub(crate) fn from_toml(source:&str)->Result<Self,String>{
        #[derive(Deserialize)]struct Root{eisschichten:Ice}
        #[derive(Deserialize)]struct Ice{fahrwerk:RunningGear}
        #[derive(Deserialize)]struct RunningGear{roboter:FrozenRobotSupportTerms}
        let terms=toml::from_str::<Root>(source).map_err(|e|format!("original robot support terms: {e}"))?.eisschichten.fahrwerk.roboter;
        terms.kleiner_roboter.validate()?;terms.grosser_roboter.validate()?;Ok(terms)
    }
    pub(crate) fn terms(&self,kind:RobotKind)->RobotSupportTerms{match kind{RobotKind::Small=>self.kleiner_roboter,RobotKind::Large=>self.grosser_roboter}}
}
impl RobotSupportTerms{
    fn validate(self)->Result<(),String>{
        if self.aufstand_m.iter().flatten().any(|v|!v.is_finite()||v.abs()>5.)
            ||[self.stufe_m,self.neigung_grad,self.unebenheit_m,self.waten_m,self.abstand_m,self.modell_breite_m].iter().any(|v|!v.is_finite())
            ||!(0.0..=1.).contains(&self.stufe_m)||self.stufe_m==0.||!(0.0..=45.).contains(&self.neigung_grad)||self.neigung_grad==0.
            ||!(0.0..=1.).contains(&self.unebenheit_m)||self.unebenheit_m==0.||self.waten_m<0.||self.schwebend||self.abstand_m!=0.
            ||!(0.1..=5.).contains(&self.modell_breite_m){return Err("invalid original grounded robot terms".into());}
        Ok(())
    }
    pub(crate) fn step_m(self)->f64{self.stufe_m}
    pub(crate) fn grade_deg(self)->f64{self.neigung_grad}
    pub(crate) fn unevenness_m(self)->f64{self.unebenheit_m}
    /// All original term bits for a future explicitly bound native profile,
    /// not a digest or a silent reinterpretation of an existing checkpoint.
    pub(crate) fn exact_terms(self)->[u64;19]{
        let mut out=[0;19];for (i,p) in self.aufstand_m.iter().flatten().enumerate(){out[i]=p.to_bits();}
        out[12]=self.stufe_m.to_bits();out[13]=self.neigung_grad.to_bits();out[14]=self.unebenheit_m.to_bits();out[15]=self.waten_m.to_bits();
        out[16]=self.schwebend as u64;out[17]=self.abstand_m.to_bits();out[18]=self.modell_breite_m.to_bits();out
    }
}

/// Actual original GLB source identity, not a path or a guessed model.
/// The consuming native original asset bank must verify the loaded file's
/// real bytes before passing the observed identity into `match_imported`.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct OriginalRobotPin{pub path:&'static str,pub blob:&'static str,pub bytes:u64}
pub(crate) fn original_robot_pin(kind:RobotKind)->OriginalRobotPin{match kind{
    RobotKind::Small=>OriginalRobotPin{path:"models/bots/kleiner_roboter.glb",blob:"2440b49d7d1b54fe91de3132a4932815370da08c",bytes:400220},
    RobotKind::Large=>OriginalRobotPin{path:"models/bots/grosser_roboter.glb",blob:"92c2cc141dbf3ed9044ab0d28629a0344645f0f7",bytes:588820},
}}
/// Immutable identity of both actual original track sources and exact
/// frozen running-gear terms. No mutable pose, owner, or checkpoint payload.
/// Only a verified original source can construct this typed profile.
#[derive(Clone,Debug,Eq,PartialEq)]
pub(crate) struct FrozenRobotTrackProfile{terms:[[u64;19];2]}
impl FrozenRobotTrackProfile{
    pub(crate) fn frozen_bytes(&self)->Result<Vec<u8>,String>{
        let p=original_robot_pin(RobotKind::Small);let q=original_robot_pin(RobotKind::Large);
        postcard::to_stdvec(&("forest-original-tracked-robot-support-v1",(p.path,p.blob,p.bytes),(q.path,q.blob,q.bytes),self.terms)).map_err(|e|e.to_string())
    }
}
/// Verify exact actual root, original source bytes and frozen support terms
/// once before constructing a new explicitly selected world. This is a
/// shared immutable proof, not another native resource or physical owner.
pub(crate) struct VerifiedRobotTrackSource{terms:FrozenRobotSupportTerms,profile:FrozenRobotTrackProfile,small:VerifiedPinnedAsset,large:VerifiedPinnedAsset}
impl VerifiedRobotTrackSource{
    pub(crate) fn verify(asset_root:&Path)->Result<Self,String>{
        let root=asset_root.canonicalize().map_err(|e|e.to_string())?;
        let balance=root.join("balancing.toml").canonicalize().map_err(|e|e.to_string())?;
        if !balance.starts_with(&root)||!balance.is_file(){return Err("robot support terms outside actual asset root".into());}
        let file=fs::File::open(balance).map_err(|e|e.to_string())?;
        if file.metadata().map_err(|e|e.to_string())?.len()>1024*1024{return Err("robot support terms exceed bounded size".into());}
        let mut text=String::new();file.take(1024*1024+1).read_to_string(&mut text).map_err(|e|e.to_string())?;
        if text.len()>1024*1024{return Err("robot support terms exceed bounded size".into());}
        let terms=FrozenRobotSupportTerms::from_toml(&text)?;
        if terms.kleiner_roboter.modell_breite_m.to_bits()!=1f64.to_bits()||terms.grosser_roboter.modell_breite_m.to_bits()!=3f64.to_bits(){return Err("selected original robot support width differs from measured model".into());}
        let profile=FrozenRobotTrackProfile{terms:[terms.terms(RobotKind::Small).exact_terms(),terms.terms(RobotKind::Large).exact_terms()]};
        let pin=|kind|{let p=original_robot_pin(kind);VerifiedPinnedAsset::verify(&root,p.path,p.bytes,p.blob)};
        Ok(Self{terms,profile,small:pin(RobotKind::Small)?,large:pin(RobotKind::Large)?})
    }
    pub(crate) fn profile(&self)->&FrozenRobotTrackProfile{&self.profile}
    pub(crate) fn terms(&self)->&FrozenRobotSupportTerms{&self.terms}
    pub(crate) fn matches_root(&self,root:&Path)->bool{self.small.matches_root(root)&&self.large.matches_root(root)}
    pub(crate) fn current(&self)->bool{self.small.unchanged()&&self.large.unchanged()}
}

/// Actual transformed POSITION bounds of one original named `Track shoe`
/// primitive in the unscaled model Ground frame. These are conservative
/// support-footprint bounds, not a new chassis mesh or fake ground hit.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct ShoeBounds{pub min:DVec3,pub max:DVec3}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct ImportedRobotHull{pub horizontal_radius_m:f64,pub bottom_m:f64,pub top_m:f64}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct MatchedOriginalTracks{kind:RobotKind,shoes:[ShoeBounds;SHOES],hull:ImportedRobotHull}
fn expected_shoes(kind:RobotKind)->[ShoeBounds;SHOES]{
    let scale=match kind{RobotKind::Small=>1.,RobotKind::Large=>3.};
    std::array::from_fn(|i|{
        let x=if i<5{-0.37}else{0.37};let z=(i%5) as f64*0.17-0.34;
        let center=DVec3::new(x,0.045,z)*scale;let half=DVec3::new(0.1175,0.032,0.08)*scale;
        ShoeBounds{min:center-half,max:center+half}
    })
}
fn bounds_close(a:ShoeBounds,b:ShoeBounds)->bool{
    a.min.is_finite()&&a.max.is_finite()&&(a.max-a.min).cmpgt(DVec3::ZERO).all()
        &&(a.min-b.min).abs().max_element()<=GEOMETRY_EPS_M&&(a.max-b.max).abs().max_element()<=GEOMETRY_EPS_M
}
impl MatchedOriginalTracks{
    /// Match actual imported immutable original shoes and actual whole-model
    /// conservative hull. There are ten load-bearing shoes; WheelSpin hubs
    /// are cosmetic and cannot supply substitute wheel support. A newer
    /// original model/asset bank needs new measured source terms, never a
    /// permissive geometry fallback. The caller still owns byte verification.
    pub(crate) fn match_imported(kind:RobotKind,actual_path:&str,actual_blob:&str,actual_bytes:u64,mut shoes:[ShoeBounds;SHOES],hull:ImportedRobotHull)->Result<Self,String>{
        let expected=original_robot_pin(kind);
        if actual_path!=expected.path||actual_blob!=expected.blob||actual_bytes!=expected.bytes||!hull.horizontal_radius_m.is_finite()||!hull.bottom_m.is_finite()||!hull.top_m.is_finite()
            ||!(0.1..=5.).contains(&hull.horizontal_radius_m)||!(-0.15..=0.1).contains(&hull.bottom_m)||!(0.15..=5.).contains(&hull.top_m){
            return Err("unmeasured or foreign actual original robot source/hull".into());}
        shoes.sort_by(|a,b|a.min.x.total_cmp(&b.min.x).then(a.min.z.total_cmp(&b.min.z)));
        if !shoes.iter().copied().zip(expected_shoes(kind)).all(|(a,b)|bounds_close(a,b))||shoes.iter().any(|s|
            s.min.y<hull.bottom_m-GEOMETRY_EPS_M||s.max.y>hull.top_m+GEOMETRY_EPS_M
                ||s.min.x.abs().max(s.max.x.abs()).hypot(s.min.z.abs().max(s.max.z.abs()))>hull.horizontal_radius_m+GEOMETRY_EPS_M){
            return Err("actual original Track shoe bounds do not match measured robot source/body".into());}
        Ok(Self{kind,shoes,hull})
    }
}
/// Ground-relative conservative occupied bounds for all yaw headings on this
/// verified support-plane tilt and actual lift, including existing body pad
/// and sphere curvature. They are derived from actual original hull, not a
/// promise that the rest of the scene is clear.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct RobotSupportEnvelope {pub radius_m:f64,pub bottom_m:f64,pub top_m:f64}
#[derive(Clone,Copy,Debug)]
pub(crate) struct RobotContactPlane{
    pub ground:DVec3,pub frame:LocalFrame,pub envelope:RobotSupportEnvelope,
    pub slope_deg:f64,pub lift_m:f64,
}
/// Cheap exact existing terrain radius read for already clear dry elevations;
/// near actual wetland/lake thresholds defer to the complete current terrain
/// classifier. No new terrain, no separate water approximation.
fn dry_earth(terrain:&ForestTerrain,dir:DVec3)->Option<DVec3>{
    let d=dir.try_normalize()?;let radius=terrain.ground_radius_m(d)?;
    let s=terrain.settings();let dry_limit=terrain.radius_m()+s.lake_level_m+s.wetland_height_m;
    let roundoff=64.*f64::EPSILON*radius.abs().max(dry_limit.abs()).max(1.);
    if radius>dry_limit+roundoff{return Some(d*radius);}
    let sample=terrain.sample(d)?;(sample.water==WaterKind::Dry).then(||sample.ground_position())
}
fn surface_at(terrain:&ForestTerrain,frost:Option<&FrostSurface>,point:DVec3,thickness_m:f64,verify_earth:&impl Fn(DVec3)->bool)->Option<(DVec3,DVec3)>{
    let dir=point.try_normalize()?;let earth=dry_earth(terrain,dir)?;
    if !verify_earth(earth){return None;}
    let snow=match frost{Some(f)=>thickness_m*f64::from(f.frost_at(dir)?)/255.,None=>0.};Some((earth,earth+dir*snow))
}
fn track_residuals(terrain:&ForestTerrain,frost:Option<&FrostSurface>,frame:LocalFrame,normal:DVec3,shoes:&[ShoeBounds;SHOES],thickness_m:f64,verify_earth:&impl Fn(DVec3)->bool)->Option<(f64,f64,f64)> {
    // All four bottom footprint corners of all ten actual shoes. No whole
    // mesh/terrain scan. The support Ground-plane offset for an actual shoe
    // is its own imported bottom_y, not a guessed decorative wheel radius.
    let (mut raise,mut low,mut high)=(f64::NEG_INFINITY,f64::INFINITY,f64::NEG_INFINITY);
    for shoe in shoes{for x in [shoe.min.x,shoe.max.x]{for z in [shoe.min.z,shoe.max.z]{
        let point=frame.local_to_body(DVec3::new(x,shoe.min.y,z));
        let (earth,surface)=surface_at(terrain,frost,point,thickness_m,verify_earth)?;
        let base=shoe.min.y+(earth-point).dot(normal);
        let req=shoe.min.y+(surface-point).dot(normal);
        if !req.is_finite()||!base.is_finite(){return None;}
        raise=raise.max(req);low=low.min(base);high=high.max(base);
    }}}
    Some((raise,low,high))
}
/// Same deterministic dry support proof can be used by a future actual
/// live traversal/restore/presentation/heat caller. The canonical paid robot
/// earth anchor remains exactly `ground`. Existing WorldSupport, actual HD
/// wood, actors and paid solid collisions remain separate mandatory gates.
/// Only measured original ten-shoe footprint and actual current ground/snow
/// elevation can place the tilted Ground pose. No nearest free teleport.
pub(crate) fn fit_original_robot_contact(terrain:&ForestTerrain,frost:&FrostSurface,ground:DVec3,heading:DVec3,
    terms:RobotSupportTerms,tracks:&MatchedOriginalTracks,thickness_m:f64)->Option<RobotContactPlane>{
    fit_original_robot_contact_checked(terrain,Some(frost),ground,heading,terms,tracks,thickness_m,|_|true)
}
/// Same actual support solve, with native current support verification for
/// every sampled earth point. None is ONLY a bare-terrain historical anchor
/// preflight; actual movement, frost clearance and presentation pass Some.
pub(crate) fn fit_original_robot_contact_checked(terrain:&ForestTerrain,frost:Option<&FrostSurface>,ground:DVec3,heading:DVec3,
    terms:RobotSupportTerms,tracks:&MatchedOriginalTracks,thickness_m:f64,verify_earth:impl Fn(DVec3)->bool)->Option<RobotContactPlane>{
    terms.validate().ok()?;
    // Existing standard support/model pairs only; a new model needs separate
    // verification of imported source, terms and frozen profile.
    let expected_width:f64=match tracks.kind{RobotKind::Small=>1.,RobotKind::Large=>3.};
    if terms.modell_breite_m.to_bits()!=expected_width.to_bits()||frost.is_some_and(|f|f.radius_m().to_bits()!=terrain.radius_m().to_bits())
        ||!thickness_m.is_finite()||!(0.0..=1.).contains(&thickness_m)||!ground.is_finite()||!heading.is_finite(){return None;}
    let up=ground.try_normalize()?;let center=terrain.sample(up)?;
    if center.water!=WaterKind::Dry||center.ground_position().distance(ground)>GEOMETRY_EPS_M||!verify_earth(ground){return None;}
    let normal=center.normal.try_normalize()?;let cos=normal.dot(up);
    if !cos.is_finite()||cos<=0.{return None;}
    let slope_deg=cos.clamp(-1.,1.).acos().to_degrees();
    if slope_deg>terms.neigung_grad{return None;}
    // One coherent body plane; heading still the actual requested heading,
    // projected onto the measured support plane. No hidden radial camera tilt.
    let forward=(heading-normal*heading.dot(normal)).try_normalize()?;
    let back=-forward;let right=normal.cross(back).try_normalize()?;
    let base=LocalFrame::from_axes(ground,right,normal,back).ok()?;
    // Yaw-independent dry support/roughness samples around the genuine hull.
    // Same 16 ring directions for any heading (centre already confirmed).
    let radial=LocalFrame::from_radial(ground,up).ok()?;
    let (mut ring_low,mut ring_high)=(0f64,0f64);
    for r in [tracks.hull.horizontal_radius_m*0.5,tracks.hull.horizontal_radius_m]{for i in 0..8{
        let a=i as f64*std::f64::consts::TAU/8.;let direction=radial.local_to_body(DVec3::new(r*a.cos(),0.,r*a.sin())).try_normalize()?;
        let earth=dry_earth(terrain,direction)?;if !verify_earth(earth){return None;}let residual=(earth-ground).dot(normal);
        if !residual.is_finite(){return None;}ring_low=ring_low.min(residual);ring_high=ring_high.max(residual);
    }}
    if ring_high-ring_low>terms.unebenheit_m{return None;}
    // Bounded lift: actual current solid terrain/snow beneath all shoe
    // corners, never a nominal hover distance. Recheck all actual corners at
    // the final lifted pose; fail closed if a changing radial projection
    // still requires a rise beyond the same small numerical tolerance.
    let (first,lo,hi)=track_residuals(terrain,frost,base,normal,&tracks.shoes,thickness_m,&verify_earth)?;
    if hi-lo>terms.unebenheit_m{return None;}
    let lift=first.max(0.);
    if !lift.is_finite()||lift>terms.unebenheit_m+thickness_m+CONTACT_EPS_M{return None;}
    let frame=base.with_origin(ground+normal*lift).ok()?;
    let (remaining,lo2,hi2)=track_residuals(terrain,frost,frame,normal,&tracks.shoes,thickness_m,&verify_earth)?;
    // Check actual original shoe clearance at the lifted position. Negative
    // remaining means the lowest current requirement is already below the
    // chosen support plane, bounded by the real allowed terrain/snow relief.
    if remaining>CONTACT_EPS_M||remaining< -(terms.unebenheit_m+thickness_m+CONTACT_EPS_M)
        ||hi2-lo2>terms.unebenheit_m||lo2< -(terms.unebenheit_m+thickness_m+CONTACT_EPS_M){return None;}
    let h=tracks.hull;let sin=(1.-cos.clamp(0.,1.).powi(2)).max(0.).sqrt();
    let extent=h.bottom_m.abs().max(h.top_m.abs());
    let horizontal=h.horizontal_radius_m+(extent+lift)*sin+BODY_PAD_M;
    let low=(h.bottom_m+lift)*cos-h.horizontal_radius_m*sin-BODY_PAD_M;
    let mut high=(h.top_m+lift)*cos+h.horizontal_radius_m*sin+BODY_PAD_M;
    let curvature_base=ground.length()+low;if curvature_base<=horizontal{return None;}
    // sqrt(base^2+x^2)-base <= x^2/(2*base); conservative radial top.
    high+=horizontal*horizontal/(2.*curvature_base);
    if !horizontal.is_finite()||!low.is_finite()||!high.is_finite()||low>high{return None;}
    Some(RobotContactPlane{ground,frame,envelope:RobotSupportEnvelope{radius_m:horizontal,bottom_m:low,top_m:high},slope_deg,lift_m:lift})
}
/// Conservative horizontal bound for every admissible original support
/// heading/lift, useful when checking the immutable reserved station corridor
/// along a retained route without re-solving all current shoe supports at
/// every historical waypoint. NOT a ground/route/contact witness.
pub(crate) fn original_route_radius_bound(terms:RobotSupportTerms,tracks:&MatchedOriginalTracks,thickness_m:f64)->Option<f64>{
    terms.validate().ok()?;
    if !thickness_m.is_finite()||!(0.0..=1.).contains(&thickness_m){return None;}
    let h=tracks.hull;let extent=h.bottom_m.abs().max(h.top_m.abs());
    let lift=terms.unebenheit_m+thickness_m+CONTACT_EPS_M;
    let r=h.horizontal_radius_m+(extent+lift)*terms.neigung_grad.to_radians().sin()+BODY_PAD_M;
    (r.is_finite()&&r>0.).then_some(r)
}

/// Optional adjacent actual sample check for the original step limit. The
/// caller must obtain both poses in the SAME terrain/frost source with its
/// own canonical bounded sweep. The existing shallow snow is not a solid
/// locomotion step: compare the actual bare-earth anchors, not visual lift.
/// Does not prove skipped intermediates or approve a route by itself.
pub(crate) fn support_step_allowed(terms:RobotSupportTerms,from:&RobotContactPlane,to:&RobotContactPlane)->bool{
    let a=from.ground.length();let b=to.ground.length();
    terms.validate().is_ok()&&a.is_finite()&&b.is_finite()&&(b-a).abs()<=terms.stufe_m+CONTACT_EPS_M
}

#[cfg(test)]
mod original_geometry_source_tests{
    use super::*;
    #[test]
    fn original_terms_and_measured_track_shape_require_exact_source(){
        let frozen=FrozenRobotSupportTerms::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        let small=frozen.terms(RobotKind::Small);let large=frozen.terms(RobotKind::Large);
        assert_eq!((small.grade_deg(),small.step_m(),small.unevenness_m()),(22.,0.12,0.12));
        assert_eq!((large.grade_deg(),large.step_m(),large.unevenness_m()),(26.,0.26,0.25));
        assert_ne!(small.exact_terms(),large.exact_terms());
        for kind in [RobotKind::Small,RobotKind::Large]{
            // Synthetic whole hull only for validation of the measured shoe
            // gate; this fixture is not a real imported chassis proof.
            let hull=ImportedRobotHull{horizontal_radius_m:3.,bottom_m:0.,top_m:3.};
            let pin=original_robot_pin(kind);let shoes=expected_shoes(kind);
            assert!(MatchedOriginalTracks::match_imported(kind,pin.path,pin.blob,pin.bytes,shoes,hull).is_ok());
            assert!(MatchedOriginalTracks::match_imported(kind,pin.path,"wrong",pin.bytes,shoes,hull).is_err());
            let mut changed=shoes;changed[0].min.y+=0.01;
            assert!(MatchedOriginalTracks::match_imported(kind,pin.path,pin.blob,pin.bytes,changed,hull).is_err());
        }
    }
}
