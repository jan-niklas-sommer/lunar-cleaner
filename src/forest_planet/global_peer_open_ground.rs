//! Preparatory E249 far-peer optical geometry: complete static original
//! nature envelopes, not a remote ray grant. Actual imported Scene(0) mesh
//! positions over ALL approved families and LODs, under the immutable HD bank.
//! No hidden scene, mesh copy, renderer, Frost query, wallet or authority.
//! Also measures the conservative original fixed-pivot native motion,
//! cap/ice and structure source envelopes. Current actual scene/topology,
//! animation ownership, actors and complete corridor proof remain separate.
//! An absent source or overlapping broad bound is never a surface hit.
use crate::{
    global_decor_render::approved_species,
    global_decor_stream::DecorLod,
    global_vegetation_icicles::owner_tree_bank::VerifiedOwnerTreeBank,
};
use bevy::{
    animation::AnimationPlayer,
    asset::AssetId,
    gltf::GltfAssetLabel,
    math::{Affine3A,DVec3},
    mesh::{PrimitiveTopology,VertexAttributeValues,skinning::SkinnedMesh},
    prelude::*,
    world_serialization::WorldAsset,
};
use std::{collections::{BTreeMap,BTreeSet},path::{Path,PathBuf},sync::OnceLock};

#[path="vegetation_cap_geometry.rs"]
mod cap_recipe;
#[path="vegetation_icicle_anchors.rs"]
mod ice_recipe;
#[path="global_peer_structure_envelopes.rs"]
pub(crate) mod structures;
#[path="global_peer_open_ground_patch.rs"]
pub(crate) mod patch;

// These exact reviewed native motion kernels define the only dynamic
// interpretation of the imported rest graphs below. Source-only revision
// of one kernel must be explicitly re-reviewed for this future candidate;
// historical save/network hashes are untouched. Normalize the checkout's
// CRLF/LF, not model bytes. Validate the compiled text once; no runtime disk
// scan and no repeated per-family/per-ray work.
fn recipe_hash(bytes:&[u8])->u64{
    let mut h=0xcbf29ce484222325u64;let mut i=0;
    while i<bytes.len(){
        if bytes[i]==b'\r'&&i+1<bytes.len()&&bytes[i+1]==b'\n'{i+=1;}
        h=(h^(bytes[i] as u64)).wrapping_mul(0x100000001b3);
        i+=1;
    }
    h
}
const MOTION_RECIPES:[(&str,&[u8],u64);19]=[
    ("cap-geometry",include_bytes!("vegetation_cap_geometry.rs"),0xd0895b52ee795141),
    ("cap-native",include_bytes!("global_vegetation_caps.rs"),0x5905b627d17b1d99),
    ("ice-anchors",include_bytes!("vegetation_icicle_anchors.rs"),0xfdac616483031e4f),
    ("ice-native",include_bytes!("global_vegetation_icicles.rs"),0xe19b30f5e0ef2cc1),
    ("living-motion",include_bytes!("global_living_nature.rs"),0x97abf1090aeb9555),
    ("building-frost",include_bytes!("global_building_frost_deform.rs"),0xc65f8ce618df6cad),
    ("building-cosmetics",include_bytes!("global_decor_cosmetics.rs"),0x5b9e82f5eb5c1d0b),
    ("base-cloth",include_bytes!("../../examples/support/forest_session_station_cloth.rs"),0xc01883914974fc7b),
    // Canonical structure families, deterministic support steps, original
    // Base and actual renderer paths are part of this future optical source
    // closure. A new model or changed placement must not silently escape it.
    ("cabin-originals",include_bytes!("preview_building_data.rs"),0xf2a6701dbe208a94),
    ("village-placement",include_bytes!("preview_world_placements.rs"),0x5b9337557dee2b12),
    ("original-support",include_bytes!("preview_world_support.rs"),0xfe63eab569b3bbd7),
    ("normal-base",homebase_recipe_bytes::PHYSICAL,0x88bd4c95a1a0dcfe),
    ("original-decor",include_bytes!("global_decor_render.rs"),0xf0a52b5861685dee),
    // Real new skin from the original source graph, convex edge clipping and
    // bounded normal lift. Also pin the actual contact ownership resolver.
    ("native-ice-skin",include_bytes!("ice_shell/mod.rs"),0xa4789c9c63357f22),
    ("native-ice-skin-geometry",include_bytes!("ice_shell/geometry.rs"),0xcd0034fb26eeb28c),
    ("native-ice-skin-exterior",include_bytes!("ice_shell/exterior.rs"),0x3fa1e19e9532616e),
    ("native-ice-skin-settings",include_bytes!("ice_shell/settings.rs"),0xd41359718901112f),
    ("native-ice-skin-material",include_bytes!("ice_shell/material.rs"),0x7bbc1abc2f714342),
    ("native-ice-contact",include_bytes!("global_object_frost.rs"),0x7e1ad4d6cedb0ad6),
];
fn reviewed_native_motion()->Result<(),String>{
    static CHECK:OnceLock<Result<(),String>>=OnceLock::new();
    CHECK.get_or_init(||{
        for (name,bytes,expected) in MOTION_RECIPES{
            if recipe_hash(bytes)!=expected{return Err(format!("native optical motion recipe requires renewed geometry review: {name}"));}
        }
        Ok(())
    }).clone()
}
/// For the future explicit optical selected profile (not old profiles).
/// Complete immutable source identity, not a live geometry witness.
pub(crate) fn frozen_motion_recipe_bytes()->Result<Vec<u8>,String>{
    reviewed_native_motion()?;
    let mut out=b"forest-peer-original-fixed-pivot-native-geometry-v2-ice-skin".to_vec();
    for (name,_,expected) in MOTION_RECIPES{
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(name.as_bytes());out.extend_from_slice(&expected.to_le_bytes());
    }
    Ok(out)
}


// Same actual original inventory as VerifiedOwnerTreeBank: 44 unique
// nature families, all three LODs. This includes the low and hard objects
// that the woody-only movement surface bank intentionally does not cover.
const FAMILY_COUNT:usize=44;
const LODS:[DecorLod;3]=[DecorLod::Lod0,DecorLod::Lod1,DecorLod::Lod2];
const SOURCE_COUNT:usize=FAMILY_COUNT*LODS.len();
// Numeric/read-work ceilings: same node/vertex/index bounds as the existing
// canonical vegetation cap reader. Failure keeps the future optical lane
// unavailable, never truncates the original vertex or source inventory.
const MAX_SOURCE_NODES:usize=8192;
const MAX_SOURCE_DEPTH:usize=64;
// Conservative relative arithmetic allowance per f32 hierarchy operation,
// not a contact radius bonus. The source Transform's quaternion is checked
// near-unit; the actual allowed animation is fixed translation/scale and
// finite rigid rotation only. Wide arbitrary-pivot bound is intentional.
const TRS_ROUND_FACTOR:f64=1.001;
const TRS_ROUND_ABS_M:f64=0.00001;
// Exact hard validation ceiling from ice_shell/settings.rs, NOT a new
// balancing setting. All three live source thicknesses must validate and
// stay within it. In the actual reviewed native skin: original transformed
// triangle corners and convex edge cuts/welds; lift is a normalized normal
// times validated width and [0,1] thickness, then folds only REDUCE lift;
// midpoint refinement/return edges and 0..1 mark retraction never enlarge
// this sphere. Include the FULL cold skin, regardless of current marks/LOD.
// f32 ceiling is represented exactly before the existing outward allowance.
pub(crate) const ICE_SKIN_MAX_MODEL_M:f64=0.1_f32 as f64;
// Reject unreasonable/nonphysical hierarchy amplification before it can
// amplify f32 rounding or generate an unbounded actual optical patch.
const MAX_SOURCE_GAIN:f64=1024.;
const MIN_SOURCE_GAIN:f64=0.0001;
const MAX_SOURCE_CONDITION:f64=64.;
// Reviewed actual roof source: prepare requires -.15<=lo.y, hi.y<1.5;
// actual support caps h to lo.y-.06..hi.y+.02, or authored zero. Retraction
// replaces only Y in that original ancestor chart. Icicle h is exactly zero.
fn frost_project_y_bound()->f64{f64::from(1.5_f32+0.02_f32).next_up()}
fn upper_norm(v:DVec3)->Option<f64>{
    if !v.is_finite(){return None;}
    let xx=(v.x*v.x).next_up();let yy=(v.y*v.y).next_up();let zz=(v.z*v.z).next_up();
    let result=((xx+yy).next_up()+zz).next_up().sqrt().next_up();
    result.is_finite().then_some(result)
}
#[derive(Clone,Copy)]
struct PivotBound{origin_radius:f64,gain:f64,min_gain:f64,condition:f64,max_gain:f64,depth:usize}
impl PivotBound{
    fn root()->Self{Self{origin_radius:0.,gain:1.,min_gain:1.,condition:1.,max_gain:1.,depth:0}}
    fn child(self,t:&Transform)->Option<Self>{
        let depth=self.depth.checked_add(1)?;
        if depth>MAX_SOURCE_DEPTH||!t.rotation.is_finite()||(t.rotation.length_squared()-1.).abs()>0.00001
            ||!t.translation.is_finite()||!t.scale.is_finite()||t.scale.abs().min_element()<=0.{return None;}
        let local_scale=f64::from(t.scale.abs().max_element());
        let local_min=f64::from(t.scale.abs().min_element());
        // Actual roof retraction uses an inverse original ancestor chart.
        // Bound conditioning of any relative prefix, not merely a final
        // apparently finite affine whose extreme ancestor scales cancel.
        let min_gain=((self.min_gain*local_min).next_down()/TRS_ROUND_FACTOR).next_down();
        let condition=((self.condition*(local_scale/local_min).next_up()).next_up()*TRS_ROUND_FACTOR).next_up();
        let origin_radius=((self.origin_radius+(self.gain*upper_norm(t.translation.as_dvec3())?).next_up()).next_up()
            *TRS_ROUND_FACTOR+TRS_ROUND_ABS_M).next_up();
        let gain=((self.gain*local_scale).next_up()*TRS_ROUND_FACTOR).next_up();
        let max_gain=self.max_gain.max(gain);
        (origin_radius.is_finite()&&origin_radius<=MAX_MODEL_RADIUS_M&&gain.is_finite()&&gain>0.
            &&min_gain>=MIN_SOURCE_GAIN&&condition<=MAX_SOURCE_CONDITION&&max_gain<=MAX_SOURCE_GAIN)
            .then_some(Self{origin_radius,gain,min_gain,condition,max_gain,depth})
    }
    fn vertex(self,p:Vec3,frost_projection:bool)->Option<f64>{
        let rest=(self.origin_radius+(self.gain*upper_norm(p.as_dvec3())?).next_up()).next_up();
        // Triangle inequality in the actual parent chart: arbitrary rigid
        // rotations about any measured ancestor pivot preserve its radius.
        // Roof frost adds at most the actual bounded Y datum at any ancestor;
        // zero-Y icicle collapse cannot increase that bound. Include every
        // source ancestor instead of guessing which labels remain active.
        let projected=if frost_projection{(self.max_gain*frost_project_y_bound()).next_up()}else{0.};
        let radius=((rest+projected).next_up()*TRS_ROUND_FACTOR+TRS_ROUND_ABS_M).next_up();
        radius.is_finite().then_some(radius)
    }
}

const MAX_SOURCE_VERTICES:usize=262_144;
const MAX_SOURCE_INDICES:usize=786_432;
const MAX_SOURCE_MESH_INSTANCES:usize=512;
const MAX_BANK_MESH_IDS:usize=8192;
const MAX_MODEL_RADIUS_M:f64=128.;

fn lod_index(lod:DecorLod)->u8 {
    match lod {DecorLod::Lod0=>0,DecorLod::Lod1=>1,DecorLod::Lod2=>2}
}
fn source_path(stem:&str,lod:DecorLod)->PathBuf {
    PathBuf::from(format!("forest/nature/{stem}_lod{}.glb",lod_index(lod)))
}
fn approved_families()->Result<BTreeMap<&'static str,f32>,String> {
    let mut families=BTreeMap::new();
    for family in approved_species() {
        if family.stem.is_empty()||!family.scale_cap.is_finite()||family.scale_cap<=0.
            ||families.insert(family.stem,family.scale_cap).is_some(){
            return Err("invalid or duplicate canonical nature family".into());
        }
    }
    if families.len()!=FAMILY_COUNT
        ||families.keys().any(|stem|LODS.into_iter().any(|lod|
            !VerifiedOwnerTreeBank::known_path(&source_path(stem,lod)))){
        return Err("incomplete exact approved original nature source list".into());
    }
    Ok(families)
}

/// Measured in the original model-holder coordinate system, including ALL
/// source meshes and their root/node/primitive transforms. Every rendered
/// triangle is within these bounds, including any visible mixture of LODs
/// after taking the family union. Not a collider and not a current scene
/// clearance witness. We deliberately include even unused source vertices
/// and source nodes whose mesh will later be hidden.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct OriginalStaticEnvelope {
    min:DVec3,
    max:DVec3,
    radius_from_model_origin_m:f64,
}
impl OriginalStaticEnvelope {
    pub(crate) fn min(self)->DVec3 {self.min}
    pub(crate) fn max(self)->DVec3 {self.max}
    pub(crate) fn radius_from_model_origin_m(self)->f64 {self.radius_from_model_origin_m}
    fn union(self,other:Self)->Self {
        Self{min:self.min.min(other.min),max:self.max.max(other.max),
            radius_from_model_origin_m:self.radius_from_model_origin_m.max(other.radius_from_model_origin_m)}
    }
}

/// Actual source inventory read; not an authority token. No strong scene/
/// mesh handle is retained here, and no copy of the CPU vertex data.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct OriginalNatureSourceInventory {
    pub scene:AssetId<WorldAsset>,
    pub mesh_instances:usize,
    pub distinct_meshes:usize,
    pub positions:usize,
    pub indices:usize,
    /// Original graph may contain authored clips; no live approval follows.
    pub authored_animation_nodes:usize,
}
struct SourceEnvelope {
    envelope:OriginalStaticEnvelope,
    native_pivot_radius_m:f64,
    inventory:OriginalNatureSourceInventory,
    meshes:BTreeSet<AssetId<Mesh>>,
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct OriginalNatureFamilyEnvelope {
    envelope:OriginalStaticEnvelope,
    canonical_scale_cap:f32,
    native_pivot_radius_m:f64,
    full_cap_depth_m:f64,
    ice_radius_model_m:f64,
    authored_animation_present:bool,
}
impl OriginalNatureFamilyEnvelope {
    pub(crate) fn model_envelope(self)->OriginalStaticEnvelope {self.envelope}
    pub(crate) fn canonical_scale_cap(self)->f32 {self.canonical_scale_cap}
    /// The actual original DecorBodyPose::plant scale is capped by
    /// nature_species. Rotation and tilt about the same immutable origin
    /// preserve this sphere. Static base only: no cap/ice/animation additions.
    pub(crate) fn max_scaled_static_radius_m(self)->f64 {
        (self.envelope.radius_from_model_origin_m*f64::from(self.canonical_scale_cap)).next_up()
    }
    /// Full native fixed-pivot/contact cap/ice envelope at the actual
    /// canonical planted scale. Contains every LOD and retained coating
    /// stage. NOT an assertion that authored animation is currently idle.
    pub(crate) fn native_radius_for_scale(self,scale:f32)->Option<f64>{
        if !scale.is_finite()||scale<=0.||scale>self.canonical_scale_cap{return None;}
        let s=f64::from(scale);
        let source=(self.native_pivot_radius_m*s).next_up();
        let ice=(self.ice_radius_model_m*s).next_up();
        let cap=(source+self.full_cap_depth_m).next_up();
        // Independent root-space generated flank skin follows the original
        // object's actual uniform scale; it is not the previous cap/icicle.
        let coat=(source+(ICE_SKIN_MAX_MODEL_M*s).next_up()).next_up();
        let radius=(cap.max(ice).max(coat)*TRS_ROUND_FACTOR+TRS_ROUND_ABS_M).next_up();
        radius.is_finite().then_some(radius)
    }
    pub(crate) fn max_scaled_native_radius_m(self)->f64{
        self.native_radius_for_scale(self.canonical_scale_cap).unwrap_or(f64::INFINITY)
    }
    pub(crate) fn authored_animation_present(self)->bool{self.authored_animation_present}
}
fn checked_bank<'a>(world:&'a World,root:&Path,tag:u64)->Result<&'a VerifiedOwnerTreeBank,String>{
    let bank=world.get_resource::<VerifiedOwnerTreeBank>()
        .ok_or("actual original HD nature bank unavailable")?;
    if bank.profile_tag()!=Some(tag)||!bank.matches_root(root){
        return Err("foreign or invalid verified original HD nature bank".into());
    }
    Ok(bank)
}

/// Actual Scene(0), including every source node and mesh, without spawning
/// any root. Iterate the original immutable WorldAsset graph once, never
/// clone it or allocate an array of transformed positions. A source must
/// be completely and actually imported before it contributes one record.
fn capture_loaded_source(world:&World,bank:&VerifiedOwnerTreeBank,path:&Path,handle:&Handle<WorldAsset>)
    ->Result<SourceEnvelope,String>{
    if !VerifiedOwnerTreeBank::known_path(path)||!bank.unchanged_file(path){
        return Err("original nature source path or pinned file stamp differs".into());
    }
    let row=capture_source_graph(world,path,handle,false)?;
    if !bank.unchanged_file(path){return Err("original nature source changed during capture".into());}
    Ok(row)
}
/// Shared bounded actual Scene(0) reader, invoked only after caller-specific
/// immutable pin proof. Source graph rotations may later move every pivot;
/// we take a conservative all-pivot bound using the actual local t/s chain.
/// This also covers nested original cloth; arbitrary authored clip
/// translation/scale/skin/morph is NOT authorized by the bound.
fn capture_source_graph(world:&World,path:&Path,handle:&Handle<WorldAsset>,frost_projection:bool)
    ->Result<SourceEnvelope,String>{
    let loader=world.get_resource::<AssetServer>().ok_or("actual original asset server missing")?;
    let actual=loader.get_path(handle.id()).ok_or("actual nature scene asset path missing")?;
    let expected=GltfAssetLabel::Scene(0).from_asset(path.to_path_buf());
    if actual.path()!=expected.path()||actual.label()!=expected.label()||actual.source()!=expected.source()
        ||!loader.is_loaded_with_dependencies(handle.id()){
        return Err("foreign, mislabeled or pending actual original Scene(0)".into());
    }
    let graph=&world.get_resource::<Assets<WorldAsset>>().and_then(|a|a.get(handle))
        .ok_or("actual original nature Scene(0) missing")?.world;
    let meshes=world.get_resource::<Assets<Mesh>>().ok_or("actual original nature meshes missing")?;
    let mut graph_rows=graph.try_query::<(Entity,Option<&ChildOf>)>()
        .ok_or("actual original nature source graph unavailable")?;
    let mut stack=Vec::new();
    let mut count=0usize;
    for (entity,parent) in graph_rows.iter(graph){
        count=count.checked_add(1).filter(|n|*n<=MAX_SOURCE_NODES)
            .ok_or("original nature source graph exceeds node budget")?;
        if parent.is_none(){stack.push((entity,None,Affine3A::IDENTITY,PivotBound::root()));}
    }
    if stack.is_empty(){return Err("actual source scene contains no graph root".into());}
    let mut visited=BTreeSet::new();
    let mut mesh_ids=BTreeSet::new();
    let mut positions=0usize;let mut indices=0usize;let mut mesh_instances=0usize;
    let mut min=DVec3::splat(f64::INFINITY);let mut max=DVec3::splat(f64::NEG_INFINITY);
    let mut radius_sq=0f64;let mut native_radius=0f64;let mut authored_animation_nodes=0usize;
    while let Some((entity,parent,prior,parent_bound))=stack.pop(){
        if !visited.insert(entity)||visited.len()>MAX_SOURCE_NODES
            ||graph.get::<ChildOf>(entity).map(ChildOf::parent)!=parent{
            return Err("repeated, foreign parent or budgeted original nature node".into());
        }
        let transform=graph.get::<Transform>(entity).ok_or("actual original nature node transform missing")?;
        if !transform.translation.is_finite()||!transform.rotation.is_finite()||!transform.scale.is_finite()
            ||transform.scale.abs().min_element()<=0.{
            return Err("invalid actual source transform".into());
        }
        let bound=parent_bound.child(transform).ok_or("invalid original fixed-pivot hierarchy or depth")?;
        if graph.get::<SkinnedMesh>(entity).is_some(){
            return Err("unbounded original skinned source geometry".into());
        }
        if let Some(player)=graph.get::<AnimationPlayer>(entity){
            if player.playing_animations().next().is_some(){
                return Err("source graph already playing unbounded authored animation".into());
            }
            authored_animation_nodes+=1;
        }
        let affine=prior*transform.compute_affine();
        let determinant=affine.matrix3.determinant();
        if !affine.is_finite()||!determinant.is_finite()||determinant.abs()<=f32::MIN_POSITIVE{
            return Err("singular or nonfinite original nature source transform".into());
        }

        if let Some(mesh_handle)=graph.get::<Mesh3d>(entity){
            let path=loader.get_path(mesh_handle.0.id()).ok_or("actual original nature primitive path missing")?;
            if path.path()!=expected.path()||path.source()!=expected.source()||path.label().is_none(){
                return Err("foreign actual original nature primitive source".into());
            }
            let mesh=meshes.get(&mesh_handle.0).ok_or("actual original nature mesh not resident")?;
            if mesh.primitive_topology()!=PrimitiveTopology::TriangleList
                ||mesh.try_has_morph_targets().ok()!=Some(false){
                return Err("unsupported original primitive topology or unbounded morph source".into());
            }
            let Ok(VertexAttributeValues::Float32x3(vertices))=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)
                else{return Err("actual original nature CPU positions unavailable".into());};
            if vertices.is_empty(){return Err("empty original nature primitive".into());}
            positions=positions.checked_add(vertices.len()).filter(|n|*n<=MAX_SOURCE_VERTICES)
                .ok_or("original nature source vertex budget exceeded")?;
            let mesh_indices=mesh.try_indices_option().map_err(|_|"actual original nature CPU indices unavailable")?;
            let elements=mesh_indices.as_ref().map_or(vertices.len(),|i|i.len());
            if elements==0||elements%3!=0||mesh_indices.is_some_and(|ids|ids.iter().any(|i|i>=vertices.len())){
                return Err("invalid actual original nature source triangles".into());
            }
            indices=indices.checked_add(elements).filter(|n|*n<=MAX_SOURCE_INDICES)
                .ok_or("original nature source index budget exceeded")?;
            mesh_instances=mesh_instances.checked_add(1).filter(|n|*n<=MAX_SOURCE_MESH_INSTANCES)
                .ok_or("original nature source mesh-instance budget exceeded")?;
            mesh_ids.insert(mesh_handle.0.id());
            for &vertex in vertices{
                let local=Vec3::from_array(vertex);
                native_radius=native_radius.max(bound.vertex(local,frost_projection).ok_or("invalid original moving-pivot vertex bound")?);
                let p=affine.transform_point3(local).as_dvec3();
                if !p.is_finite(){return Err("nonfinite original nature source vertex".into());}
                min=min.min(p);max=max.max(p);
                // Outward products/sums, not a possibly inward rounded
                // SIMD norm. Every convex source triangle is contained.
                let xx=(p.x*p.x).next_up();
                let yy=(p.y*p.y).next_up();
                let zz=(p.z*p.z).next_up();
                let upper=((xx+yy).next_up()+zz).next_up();
                radius_sq=radius_sq.max(upper);
            }
        }
        if let Some(children)=graph.get::<Children>(entity){
            if stack.len().checked_add(children.len()).is_none_or(|n|n>MAX_SOURCE_NODES){
                return Err("original nature scene pending subtree exceeds node budget".into());
            }
            stack.extend(children.iter().map(|child|(child,Some(entity),affine,bound)));
        }
    }
    if visited.len()!=count||mesh_instances==0||positions==0||indices==0||mesh_ids.is_empty()
        ||!min.is_finite()||!max.is_finite()||min.cmpgt(max).any()||min==max
        ||!radius_sq.is_finite()||radius_sq<=0.{
        return Err("incomplete actual original nature scene/geometry inventory".into());
    }
    // Length arithmetic is f64 over the actual transformed f32 positions.
    // Round the measured radius outward. Further body-space/render/dynamic
    // allowances are required separately; never use this as a collision hull.
    let radius=radius_sq.sqrt().next_up();
    let native_pivot_radius_m=native_radius.max(radius);
    if !radius.is_finite()||radius>MAX_MODEL_RADIUS_M||!native_pivot_radius_m.is_finite()
        ||native_pivot_radius_m>MAX_MODEL_RADIUS_M{
        return Err("original source extent or conservative fixed-pivot bound exceeds budget".into());
    }
    Ok(SourceEnvelope{
        envelope:OriginalStaticEnvelope{min,max,radius_from_model_origin_m:radius},
        native_pivot_radius_m,
        inventory:OriginalNatureSourceInventory{scene:handle.id(),mesh_instances,
            distinct_meshes:mesh_ids.len(),positions,indices,authored_animation_nodes},
        meshes:mesh_ids,
    })
}

/// No caller-supplied radius, bounds, acceptance bool or path. The eventual
/// explicit native loader may acquire one original approved Scene(0) at a
/// time via its existing AssetServer, call capture_loaded, then release that
/// handle. No new runtime registration or mass synchronous loading here.
pub(crate) struct OriginalNatureEnvelopeBuilder {
    root:PathBuf,
    bank_tag:u64,
    families:BTreeMap<&'static str,f32>,
    rows:BTreeMap<(&'static str,DecorLod),SourceEnvelope>,
    mesh_ids:BTreeSet<AssetId<Mesh>>,
}
impl OriginalNatureEnvelopeBuilder {
    pub(crate) fn begin(world:&World,root:&Path)->Result<Self,String>{
        reviewed_native_motion()?;
        let root=root.canonicalize().map_err(|e|format!("original nature source root: {e}"))?;
        let tag=world.get_resource::<VerifiedOwnerTreeBank>().and_then(VerifiedOwnerTreeBank::profile_tag)
            .ok_or("actual verified original nature profile required")?;
        checked_bank(world,&root,tag)?;
        Ok(Self{root,bank_tag:tag,families:approved_families()?,rows:BTreeMap::new(),mesh_ids:BTreeSet::new()})
    }
    pub(crate) fn remaining(&self)->usize{SOURCE_COUNT-self.rows.len()}
    /// Exact next source path for the one future bounded original asset-load
    /// operation. Path is derived from the same existing approved species/LOD
    /// recipe, not an arbitrary supplied GLB or another asset namespace.
    pub(crate) fn next(&self)->Option<(&'static str,DecorLod,PathBuf)>{
        for &stem in self.families.keys(){
            for lod in LODS {
                if !self.rows.contains_key(&(stem,lod)){return Some((stem,lod,source_path(stem,lod)));}
            }
        }
        None
    }
    pub(crate) fn capture_loaded(&mut self,world:&World,handle:&Handle<WorldAsset>)->Result<(),String>{
        let (stem,lod,path)=self.next().ok_or("all exact original nature sources already captured")?;
        let bank=checked_bank(world,&self.root,self.bank_tag)?;
        let row=capture_loaded_source(world,bank,&path,handle)?;
        // A path-specific Scene(0) can never satisfy a different source slot.
        // Do not add a prefix if global metadata work budget has been exceeded.
        if self.rows.values().any(|v|v.inventory.scene==row.inventory.scene){
            return Err("duplicate actual original nature source scene identity".into());
        }
        let extra=row.meshes.difference(&self.mesh_ids).count();
        if self.mesh_ids.len().checked_add(extra).is_none_or(|n|n>MAX_BANK_MESH_IDS){
            return Err("original nature envelope bank mesh identity budget exceeded".into());
        }
        self.mesh_ids.extend(row.meshes.iter().copied());
        self.rows.insert((stem,lod),row);
        Ok(())
    }
    /// Incomplete, stale, changed or absent source proof cannot produce a
    /// partial index advertised as complete. Exact regular source stamps
    /// rechecked once over all captured originals at this publication point.
    pub(crate) fn finish(self,world:&World)->Result<VerifiedOriginalNatureEnvelopes,String>{
        let bank=checked_bank(world,&self.root,self.bank_tag)?;
        if self.rows.len()!=SOURCE_COUNT||self.next().is_some(){
            return Err("complete all-family/all-LOD original nature geometry required".into());
        }
        let mut families=BTreeMap::new();
        let mut scenes=BTreeSet::new();
        for (stem,cap) in self.families {
            let mut family:Option<OriginalStaticEnvelope>=None;
            let mut pivot=0f64;let mut cap_depth=0f64;let mut animated=false;
            let tree=stem.starts_with("trees/")||stem.starts_with("conifers/");
            for lod in LODS {
                let row=self.rows.get(&(stem,lod)).ok_or("original nature source row missing")?;
                if !bank.unchanged_file(&source_path(stem,lod))||!scenes.insert(row.inventory.scene) {
                    return Err("stale or duplicate actual original nature source row".into());
                }
                family=Some(family.map_or(row.envelope,|old|old.union(row.envelope)));
                pivot=pivot.max(row.native_pivot_radius_m);
                animated|=row.inventory.authored_animation_nodes>0;
                let style=cap_recipe::style(stem,tree,usize::from(lod_index(lod)));
                if !style.depth.is_finite()||style.depth<0.{return Err("invalid actual original full native cap thickness".into());}
                cap_depth=cap_depth.max(f64::from(style.depth));
            }
            let envelope=family.ok_or("original nature family without source geometry")?;
            // HD native icicles use the *verified actual original* measured
            // slots/masks. Include every slot even when its LOD/cap/mark
            // currently hides it. Full cone retraction stays within this
            // sphere about its measured anchor, no invented tree-wide cap.
            let mut ice=0f64;
            if tree {
                let measured=bank.family(stem).ok_or("actual HD original ice family missing")?;
                let present=measured.slots.iter().enumerate().fold(0u8,|mask,(i,a)|mask|if a.is_some(){1u8<<i}else{0});
                if measured.masks.iter().any(|m|*m&!present!=0){return Err("foreign original HD ice LOD mask".into());}
                let full=f64::from(ice_recipe::ICE_LENGTH_MIN_M+ice_recipe::ICE_LENGTH_SPAN_M).next_up();
                for a in measured.slots.into_iter().flatten(){
                    if a.into_iter().any(|x|!x.is_finite())||a[3]<=0.{return Err("invalid actual HD original ice slot".into());}
                    let anchor=upper_norm(DVec3::new(f64::from(a[0]),f64::from(a[1]),f64::from(a[2])))
                        .ok_or("invalid actual original ice anchor")?;
                    ice=ice.max(((anchor+full).next_up()+f64::from(a[3])).next_up());
                }
            }
            families.insert(stem,OriginalNatureFamilyEnvelope{envelope,canonical_scale_cap:cap,native_pivot_radius_m:pivot,
                full_cap_depth_m:cap_depth,ice_radius_model_m:ice,authored_animation_present:animated});
        }
        let max_scaled_static_radius_m=families.values().map(|f|f.max_scaled_static_radius_m())
            .reduce(f64::max).ok_or("original nature family union empty")?;
        let max_scaled_native_radius_m=families.values().map(|f|f.max_scaled_native_radius_m())
            .reduce(f64::max).ok_or("original native dynamic nature union empty")?;
        if families.len()!=FAMILY_COUNT||scenes.len()!=SOURCE_COUNT||!max_scaled_static_radius_m.is_finite()
            ||!max_scaled_native_radius_m.is_finite()||max_scaled_native_radius_m>MAX_MODEL_RADIUS_M{
            return Err("incomplete actual original nature envelope family union".into());
        }
        Ok(VerifiedOriginalNatureEnvelopes{root:self.root,bank_tag:self.bank_tag,rows:self.rows,
            families,scenes,mesh_ids:self.mesh_ids,max_scaled_static_radius_m,max_scaled_native_radius_m,valid:true})
    }
    /// The future single native source observer must discard a partly
    /// measured index immediately on a modified source asset. A normal
    /// unreferenced asset unload alone is not a new model source.
    pub(crate) fn owns_scene(&self,id:AssetId<WorldAsset>)->bool{
        self.rows.values().any(|r|r.inventory.scene==id)
    }
    pub(crate) fn owns_mesh(&self,id:AssetId<Mesh>)->bool{self.mesh_ids.contains(&id)}
}

/// Complete static original nature model extent index. Small immutable
/// metadata only; no strong asset handles. Private fields and the actual
/// verified-import builder are its sole construction path. NEVER sufficient
/// to decide first optical contact/absence or to authorize a ground pulse.
#[derive(Resource)]
pub(crate) struct VerifiedOriginalNatureEnvelopes {
    root:PathBuf,
    bank_tag:u64,
    rows:BTreeMap<(&'static str,DecorLod),SourceEnvelope>,
    families:BTreeMap<&'static str,OriginalNatureFamilyEnvelope>,
    scenes:BTreeSet<AssetId<WorldAsset>>,
    mesh_ids:BTreeSet<AssetId<Mesh>>,
    max_scaled_static_radius_m:f64,
    max_scaled_native_radius_m:f64,
    valid:bool,
}
impl VerifiedOriginalNatureEnvelopes {
    /// This checks the selected immutable *bank*, not live scene geometry.
    /// Actual current native proof must also observe asset-change events and
    /// dynamic/contact geometry independently before any eventual use.
    pub(crate) fn matches_bank(&self,world:&World)->bool{
        self.valid&&reviewed_native_motion().is_ok()&&checked_bank(world,&self.root,self.bank_tag).is_ok()
    }
    pub(crate) fn family(&self,world:&World,stem:&str)->Option<OriginalNatureFamilyEnvelope>{
        self.matches_bank(world).then_some(())?;
        // Exact per-family three files (not 132 hashes per ray) are checked
        // again before exposing a static source extent from the index.
        let (stem,model)=self.families.get_key_value(stem)?;
        let bank=checked_bank(world,&self.root,self.bank_tag).ok()?;
        LODS.into_iter().all(|lod|bank.unchanged_file(&source_path(stem,lod))).then_some(*model)
    }
    pub(crate) fn source(&self,world:&World,stem:&'static str,lod:DecorLod)->Option<(OriginalStaticEnvelope,OriginalNatureSourceInventory)>{
        self.matches_bank(world).then_some(())?;
        let bank=checked_bank(world,&self.root,self.bank_tag).ok()?;
        bank.unchanged_file(&source_path(stem,lod)).then_some(())?;
        let row=self.rows.get(&(stem,lod))?;
        Some((row.envelope,row.inventory))
    }
    /// Global bound for selecting the canonical source-anchor patch, static
    /// original vertices ONLY. Caller must independently include every
    /// possible current dynamic cap/ice/model extension and proof margin.
    /// A changed file in any family revokes this maximum. Intended as a
    /// bounded occasional patch-preparation read, not per-ray work.
    pub(crate) fn max_scaled_static_radius(&self,world:&World)->Option<f64>{
        self.matches_bank(world).then_some(())?;
        let bank=checked_bank(world,&self.root,self.bank_tag).ok()?;
        self.families.keys().all(|stem|LODS.into_iter().all(|lod|bank.unchanged_file(&source_path(stem,lod))))
            .then_some(self.max_scaled_static_radius_m)
    }
    /// Source selection radius including EVERY actual native fixed-pivot
    /// rotated family, full cap/refinement, original ice and all LODs.
    /// Must be validated before choosing a complete canonical anchor patch.
    /// Live source/actor/topology/animation leases remain mandatory.
    pub(crate) fn max_scaled_native_radius(&self,world:&World)->Option<f64>{
        self.max_scaled_static_radius(world).map(|_|self.max_scaled_native_radius_m)
    }
    pub(crate) fn owns_scene(&self,id:AssetId<WorldAsset>)->bool{self.scenes.contains(&id)}
    pub(crate) fn owns_mesh(&self,id:AssetId<Mesh>)->bool{self.mesh_ids.contains(&id)}
    /// Actual selected source observer calls this on any source mutation or
    /// bank invalidation; no automatic recovery on a changed original.
    pub(crate) fn invalidate(&mut self){self.valid=false;}
}

#[path = "world_design/homebase_recipe_bytes.rs"] mod homebase_recipe_bytes;
