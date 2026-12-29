//! Preparatory E249 far-peer optical geometry: complete static original
//! nature envelopes, not a remote ray grant. Actual imported Scene(0) mesh
//! positions over ALL approved families and LODs, under the immutable HD bank.
//! No hidden scene, mesh copy, renderer, Frost query, wallet or authority.
//! Dynamic snow/icicles, full village/Base geometry, paid topology, actor and
//! current source/coverage remain separate mandatory proofs. Never interpret
//! an absent source envelope, or an overlapping broad bound, as a surface hit.
use crate::{
    global_decor_render::approved_species,
    global_decor_stream::DecorLod,
    global_vegetation_icicles::owner_tree_bank::VerifiedOwnerTreeBank,
};
use bevy::{
    asset::AssetId,
    gltf::GltfAssetLabel,
    math::{Affine3A,DVec3},
    mesh::{PrimitiveTopology,VertexAttributeValues},
    prelude::*,
    world_serialization::WorldAsset,
};
use std::{collections::{BTreeMap,BTreeSet},path::{Path,PathBuf}};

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
}
struct SourceEnvelope {
    envelope:OriginalStaticEnvelope,
    inventory:OriginalNatureSourceInventory,
    meshes:BTreeSet<AssetId<Mesh>>,
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct OriginalNatureFamilyEnvelope {
    envelope:OriginalStaticEnvelope,
    canonical_scale_cap:f32,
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
    let loader=world.get_resource::<AssetServer>().ok_or("actual nature asset server missing")?;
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
        if parent.is_none(){stack.push((entity,None,Affine3A::IDENTITY));}
    }
    if stack.is_empty(){return Err("actual source scene contains no graph root".into());}
    let mut visited=BTreeSet::new();
    let mut mesh_ids=BTreeSet::new();
    let mut positions=0usize;let mut indices=0usize;let mut mesh_instances=0usize;
    let mut min=DVec3::splat(f64::INFINITY);let mut max=DVec3::splat(f64::NEG_INFINITY);
    let mut radius_sq=0f64;
    while let Some((entity,parent,prior))=stack.pop(){
        if !visited.insert(entity)||visited.len()>MAX_SOURCE_NODES
            ||graph.get::<ChildOf>(entity).map(ChildOf::parent)!=parent{
            return Err("repeated, foreign parent or budgeted original nature node".into());
        }
        let transform=graph.get::<Transform>(entity).ok_or("actual original nature node transform missing")?;
        if !transform.translation.is_finite()||!transform.rotation.is_finite()||!transform.scale.is_finite()
            ||transform.scale.abs().min_element()<=0.{
            return Err("invalid actual source transform".into());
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
            if mesh.primitive_topology()!=PrimitiveTopology::TriangleList {
                return Err("unsupported original nature primitive topology".into());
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
                let p=affine.transform_point3(Vec3::from_array(vertex)).as_dvec3();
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
            stack.extend(children.iter().map(|child|(child,Some(entity),affine)));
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
    if !radius.is_finite()||radius>MAX_MODEL_RADIUS_M||!bank.unchanged_file(path){
        return Err("original nature source extent or final pinned stamp unavailable".into());
    }
    Ok(SourceEnvelope{
        envelope:OriginalStaticEnvelope{min,max,radius_from_model_origin_m:radius},
        inventory:OriginalNatureSourceInventory{scene:handle.id(),mesh_instances,
            distinct_meshes:mesh_ids.len(),positions,indices},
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
            for lod in LODS {
                let row=self.rows.get(&(stem,lod)).ok_or("original nature source row missing")?;
                if !bank.unchanged_file(&source_path(stem,lod))||!scenes.insert(row.inventory.scene) {
                    return Err("stale or duplicate actual original nature source row".into());
                }
                family=Some(family.map_or(row.envelope,|old|old.union(row.envelope)));
            }
            let envelope=family.ok_or("original nature family without source geometry")?;
            families.insert(stem,OriginalNatureFamilyEnvelope{envelope,canonical_scale_cap:cap});
        }
        let max_scaled_static_radius_m=families.values().map(|f|f.max_scaled_static_radius_m())
            .reduce(f64::max).ok_or("original nature family union empty")?;
        if families.len()!=FAMILY_COUNT||scenes.len()!=SOURCE_COUNT||!max_scaled_static_radius_m.is_finite(){
            return Err("incomplete actual original nature envelope family union".into());
        }
        Ok(VerifiedOriginalNatureEnvelopes{root:self.root,bank_tag:self.bank_tag,rows:self.rows,
            families,scenes,mesh_ids:self.mesh_ids,max_scaled_static_radius_m,valid:true})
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
    valid:bool,
}
impl VerifiedOriginalNatureEnvelopes {
    /// This checks the selected immutable *bank*, not live scene geometry.
    /// Actual current native proof must also observe asset-change events and
    /// dynamic/contact geometry independently before any eventual use.
    pub(crate) fn matches_bank(&self,world:&World)->bool{
        self.valid&&checked_bank(world,&self.root,self.bank_tag).is_ok()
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
    pub(crate) fn owns_scene(&self,id:AssetId<WorldAsset>)->bool{self.scenes.contains(&id)}
    pub(crate) fn owns_mesh(&self,id:AssetId<Mesh>)->bool{self.mesh_ids.contains(&id)}
    /// Actual selected source observer calls this on any source mutation or
    /// bank invalidation; no automatic recovery on a changed original.
    pub(crate) fn invalidate(&mut self){self.valid=false;}
}
