//! E342 detached original-asset adapters. No Scene spawn, no GPU, no second
//! save or rendering path. Bind the actual selected asset package and its
//! byte pins before baking. Unsupported geometry never becomes dry or zero.
use super::{CanonicalFrostSurface, FrozenPlacement, ObjectAreaBake, ObjectAreaBinding,
    ObjectAreaDomain, PlacementFrost, SurfaceFamily, Error};
use crate::{
    global_decor_render::{building_paths, nature_path, DecorBodyPose},
    global_decor_stream::{DecorId, DecorLod},
    layout::{ForestLayout, VegetationAnchor},
    terrain::ForestTerrain,
};
use bevy::{asset::RenderAssetUsages, gltf::gltf,
    math::Affine3A, mesh::{Indices, PrimitiveTopology}, prelude::*};
use std::{
    collections::{BTreeMap, BTreeSet}, fs, io::Read, path::{Path, PathBuf},
    sync::Arc,
};
#[allow(dead_code)]
#[path = "vegetation_cap_geometry.rs"]
mod caps;

const MAX_GLTF_BYTES:u64=32*1024*1024;
const MAX_VERTICES:usize=262_144;
const MAX_INDICES:usize=786_432;
const MAX_SCENE_NODES:usize=8_192;
const MAX_CAP_VERTICES:usize=80_000;

/// The same original byte verifier used by the selected package's startup
/// proof must be passed here; do not check only a pathname or manifest flag.
/// The binding points to that frozen source recipe, not to an arbitrary
/// directory found on disk.
pub struct OriginalAssetSource<'a> {
    root:PathBuf,
    binding:ObjectAreaBinding,
    verify:&'a dyn Fn(&str,&[u8])->bool,
}
impl<'a> OriginalAssetSource<'a> {
    pub fn new(root:&Path,binding:ObjectAreaBinding,verify:&'a dyn Fn(&str,&[u8])->bool)->Result<Self,Error>{
        if binding.surface_revision==0{return Err(Error::AuthorityChanged);}
        let root=root.canonicalize().map_err(|_|Error::MissingContactGeometry)?;
        if !root.is_dir(){return Err(Error::MissingContactGeometry);}
        Ok(Self{root,binding,verify})
    }
    pub fn binding(&self)->ObjectAreaBinding{self.binding}
    pub(crate) fn asset_root(&self)->&Path { &self.root }
    pub(crate) fn read(&self,relative:&str)->Result<Vec<u8>,Error>{
        if !relative.starts_with("forest/")||!relative.ends_with("_lod0.glb")
            ||relative.split('/').any(|p|p.is_empty()||p==".."||p=="."){
            return Err(Error::InvalidGeometry);
        }
        let path=self.root.join(relative).canonicalize().map_err(|_|Error::MissingContactGeometry)?;
        if !path.starts_with(&self.root)||!path.is_file(){return Err(Error::AuthorityChanged);}
        let file=fs::File::open(path).map_err(|_|Error::MissingContactGeometry)?;
        let before=file.metadata().map_err(|_|Error::MissingContactGeometry)?;
        let n=before.len();
        if n==0||n>MAX_GLTF_BYTES{return Err(Error::WorkLimit);}
        let mut bytes=Vec::with_capacity(n as usize);
        file.take(MAX_GLTF_BYTES+1).read_to_end(&mut bytes).map_err(|_|Error::InvalidGeometry)?;
        if bytes.len() as u64!=n||!(self.verify)(relative,&bytes){
            return Err(Error::AuthorityChanged);
        }
        Ok(bytes)
    }
}
struct Part {
    mesh_name:String,
    material:String,
    local:Affine3A,
    vertices:Vec<[f32;3]>,
    indices:Vec<u32>,
}
/// Mirrors the established source-audit Scene(0) traversal, including root
/// node transforms and reverse primitive traversal. Reject anything dynamic
/// or incomplete, instead of silently manufacturing a smaller area.
fn parts(bytes:&[u8])->Result<Vec<Part>,Error>{
    let file=gltf::Gltf::from_slice(bytes).map_err(|_|Error::InvalidGeometry)?;
    let blob=file.blob.as_deref().ok_or(Error::MissingContactGeometry)?;
    if file.buffers().any(|b|!matches!(b.source(),gltf::buffer::Source::Bin)
        ||b.length()>blob.len()){
        return Err(Error::InvalidGeometry);
    }
    if file.views().any(|v|v.offset().checked_add(v.length()).is_none_or(|n|n>blob.len())){
        return Err(Error::InvalidGeometry);
    }
    let scene=file.scenes().next().ok_or(Error::MissingContactGeometry)?;
    let mut stack:Vec<_>=scene.nodes().map(|n|(n,Mat4::IDENTITY)).collect();
    let mut seen=BTreeSet::new();
    let mut result=Vec::new();
    let mut total_v=0usize;
    let mut total_i=0usize;
    while let Some((node,parent))=stack.pop(){
        if !seen.insert(node.index())||seen.len()>MAX_SCENE_NODES||node.skin().is_some()
            ||node.weights().is_some(){
            return Err(Error::ForeignOrMalformedHierarchy);
        }
        let transform=parent*Mat4::from_cols_array_2d(&node.transform().matrix());
        let local=Affine3A::from_mat4(transform);
        let det=local.matrix3.determinant();
        if !local.is_finite()||!det.is_finite()||det<=0.{
            // Production proofs must first establish the mesh winding through
            // mirrored scenes. No speculative triangle flip for nonuniform LOD.
            return Err(Error::InvalidPose);
        }
        stack.extend(node.children().map(|n|(n,transform)));
        let Some(mesh)=node.mesh() else{continue};
        for p in mesh.primitives().collect::<Vec<_>>().into_iter().rev(){
            if p.mode()!=gltf::mesh::Mode::Triangles||p.morph_targets().len()!=0{
                return Err(Error::InvalidGeometry);
            }
            let vertex_count=p.get(&gltf::Semantic::Positions).ok_or(Error::MissingContactGeometry)?.count();
            let index_count=p.indices().map_or(vertex_count,|i|i.count());
            total_v=total_v.checked_add(vertex_count).ok_or(Error::WorkLimit)?;
            total_i=total_i.checked_add(index_count).ok_or(Error::WorkLimit)?;
            if total_v>MAX_VERTICES||total_i>MAX_INDICES{return Err(Error::WorkLimit);}
            let reader=p.reader(|buffer|matches!(buffer.source(),gltf::buffer::Source::Bin).then_some(blob));
            let vertices:Vec<_>=reader.read_positions().ok_or(Error::MissingContactGeometry)?.collect();
            let indices:Vec<u32>=match reader.read_indices(){
                Some(i)=>i.into_u32().collect(),
                None=>(0..u32::try_from(vertices.len()).map_err(|_|Error::WorkLimit)?).collect(),
            };
            if vertex_count!=vertices.len()||index_count!=indices.len(){return Err(Error::InvalidGeometry);}
            if vertices.is_empty()||indices.is_empty()||indices.len()%3!=0
                ||vertices.iter().any(|&p|!Vec3::from_array(p).is_finite()
                    ||!local.transform_point3(Vec3::from_array(p)).is_finite())
                ||indices.iter().any(|&i|i as usize>=vertices.len()){
                return Err(Error::InvalidGeometry);
            }
            result.push(Part{mesh_name:mesh.name().unwrap_or("").into(),
                material:p.material().name().unwrap_or("").into(),local,vertices,indices});
        }
    }
    if result.is_empty(){return Err(Error::MissingContactGeometry);}
    Ok(result)
}
impl Part {
    fn triangles(&self)->impl Iterator<Item=[Vec3;3]>+'_{
        self.indices.chunks_exact(3).map(|t|[t[0],t[1],t[2]].map(|i|
            self.local.transform_point3(Vec3::from_array(self.vertices[i as usize]))))
    }
    fn cap_extract(self,style:caps::SnowStyle,faces:&mut Vec<caps::Face>){
        let mut mesh=Mesh::new(PrimitiveTopology::TriangleList,RenderAssetUsages::MAIN_WORLD);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION,self.vertices);
        mesh.insert_indices(Indices::U32(self.indices));
        caps::extract(&mesh,&self.local,style,faces);
    }
}

/// Actual one-sided *support* geometry used by the existing authored-cabin
/// exterior selection. This is a geometric source, not a binding proof for
/// the newer lifted ice shell or separately authored railing/icicle deposits.
pub fn cabin_support(source:&OriginalAssetSource<'_>,model:&str)->Result<CanonicalFrostSurface,Error>{
    let rows=source.cabin_rows(model)?;
    CanonicalFrostSurface::from_original_cabin(model,Vec3::ONE,rows.iter())
}
/// This opaque source carries actual original Scene(0) rows. The native
/// ice-shell module (which owns its exact Builder and settings) consumes
/// them without another geometry interpretation or copied lift algorithm.
pub(crate) struct CabinRows(Vec<Part>);
impl CabinRows {
    pub(crate) fn iter(&self)->impl Iterator<Item=(&str,&str,[Vec3;3])>+'_ {
        self.0.iter().flat_map(|p|p.triangles().map(move |t|(p.mesh_name.as_str(),p.material.as_str(),t)))
    }
}
impl OriginalAssetSource<'_> {
    pub(crate) fn cabin_rows(&self,model:&str)->Result<CabinRows,Error>{
        if super::exterior::Exterior::for_model(model).is_none(){return Err(Error::MissingContactGeometry);}
        let (path,_)=building_paths(model,DecorLod::Lod0);
        let bytes=self.read(&path)?;
        Ok(CabinRows(parts(&bytes)?))
    }
}
/// Freeze the *actual* authored LOD0 cap candidate for precisely this
/// deterministic placement. choose_faces depends on metre scale and drift:
/// a shape cannot be cached by species alone. No whole leaf mesh is counted.
/// Returned data is deliberately not yet a cold-placement proof: cap+mantle
/// and per-icicle overlaps need the shared product frost-area contract.
pub struct CapGeometry {
    /// One actual outer face per selected cap triangle; rim geometry was not
    /// added to the area. Mark reads in presentation currently use MIN(base,
    /// rest) at each anchor, so both coordinate sets are preserved.
    pub faces:Vec<([Vec3;3],[Vec3;3])>,
    pub scale:f32,
}
pub fn placement_cap(source:&OriginalAssetSource<'_>,terrain:&ForestTerrain,plant:&VegetationAnchor)
    ->Result<CapGeometry,Error>{
    let path=nature_path(plant,DecorLod::Lod0);
    let pose=DecorBodyPose::plant(plant,terrain).map_err(|_|Error::InvalidPose)?;
    if !pose.scale.is_finite()||pose.scale.x<=0.||pose.scale.x!=pose.scale.y||pose.scale.y!=pose.scale.z{
        return Err(Error::InvalidPose);
    }
    let tree=path.contains("/trees/")||path.contains("/conifers/");
    let st=caps::style(&path,tree,0);
    let bytes=source.read(&path)?;
    let mut raw=Vec::new();
    for p in parts(&bytes)?{p.cap_extract(st,&mut raw);}
    let exposed=caps::exposed_faces(raw,st);
    let at=GlobalTransform::from(Transform::from_scale(pose.scale));
    let mut chosen=caps::choose_faces(&exposed,&at,st);
    chosen.truncate(MAX_CAP_VERTICES/15);
    if chosen.is_empty(){return Err(Error::MissingContactGeometry);}
    let surface=caps::surface(&chosen,st.depth,|_,_|1.);
    if surface.anchors.len()>MAX_CAP_VERTICES||surface.indices.len()%3!=0{
        return Err(Error::WorkLimit);
    }
    let mut faces=Vec::new();
    for tri in surface.indices.chunks_exact(3){
        let [a,b,c]=[tri[0],tri[1],tri[2]].map(|i|surface.anchors.get(i as usize));
        let [Some(a),Some(b),Some(c)]=[a,b,c] else{return Err(Error::InvalidGeometry)};
        // A skirt contains at least one of its authored bottom anchors, which
        // has exactly zero depth. Count the paired outward top only.
        if [a,b,c].iter().any(|p|p.depth==0.){continue;}
        let support=[a.base,b.base,c.base];
        let rest=[a,b,c].map(|p|Vec3::from_array(p.position()));
        if rest.iter().chain(&support).any(|p|!p.is_finite()){return Err(Error::InvalidGeometry);}
        faces.push((support,rest));
    }
    if faces.is_empty(){return Err(Error::MissingContactGeometry);}
    Ok(CapGeometry{faces,scale:pose.scale.x})
}

/// Detached immutable classification tied to the same frozen placement recipe.
/// A caller must supply the actual E340 *object* dry exclusion (not the
/// ground clearing radius) and complete geometry keys for all other objects.
/// This API is intentionally incapable of treating an unknown ID as dry.
pub struct FrozenGeometryBank {
    binding:ObjectAreaBinding,
    shapes:BTreeMap<u32,Arc<CanonicalFrostSurface>>,
    cold:BTreeMap<DecorId,u32>,
    dry:BTreeSet<DecorId>,
}
impl FrozenGeometryBank {
    pub fn new(binding:ObjectAreaBinding)->Self{
        Self{binding,shapes:BTreeMap::new(),cold:BTreeMap::new(),dry:BTreeSet::new()}
    }
    /// Integrate only from actual verified outer frost/contact proof. For
    /// vegetation these coordinates are the *unscaled template* metre frame;
    /// ObjectAreaBake applies the single canonical placement scale. The
    /// scaled placement cap/icicle diagnostics must NOT be added directly. In
    /// particular a support audit or a naked cap candidate does not qualify.
    pub fn add_verified_surface(&mut self,key:u32,family:SurfaceFamily,
        triangles:impl IntoIterator<Item=[Vec3;3]>)->Result<(),Error>{
        self.add_verified_shape(key,CanonicalFrostSurface::from_validated_frost_skin(family,triangles)?)
    }
    pub fn add_verified_shape(&mut self,key:u32,shape:CanonicalFrostSurface)->Result<(),Error>{
        if self.shapes.contains_key(&key){return Err(Error::AuthorityChanged);}
        self.shapes.insert(key,Arc::new(shape));
        Ok(())
    }
    pub fn attach_cold(&mut self,id:DecorId,key:u32)->Result<(),Error>{
        if !self.shapes.contains_key(&key)||self.dry.contains(&id)||self.cold.contains_key(&id){
            return Err(Error::AuthorityChanged);
        }
        self.cold.insert(id,key); Ok(())
    }
    pub fn attach_recipe_dry(&mut self,id:DecorId)->Result<(),Error>{
        if self.cold.contains_key(&id)||!self.dry.insert(id){return Err(Error::AuthorityChanged);}
        Ok(())
    }
    /// Feed the existing ObjectAreaBake's independent full frozen-roster
    /// traversal. Returning this builder does not activate or commit any area;
    /// each cell/village must prove every placement, then finish().
    pub fn into_bake<'a>(self,layout:&'a ForestLayout,terrain:&'a ForestTerrain,
        max_roster_bytes:usize)->Result<ObjectAreaBake<'a,impl for<'p> FnMut(FrozenPlacement<'p>)->Result<PlacementFrost,Error>+'a>,Error>{
        let Self{binding,shapes,mut cold,mut dry}=self;
        ObjectAreaBake::new(binding,layout,terrain,shapes,max_roster_bytes,move |p| {
            let id=match p {FrozenPlacement::Building(b)=>DecorId::Building(b.id),
                FrozenPlacement::Vegetation(v)=>DecorId::Vegetation(v.id)};
            if dry.remove(&id){return Ok(PlacementFrost::Dry); }
            cold.remove(&id).map(PlacementFrost::Cold).ok_or(Error::MissingContactGeometry)
        })
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn triangle_file(transform:f32)->Vec<u8>{
        // Parser/hierarchy fixture only; not a production area or GLB-bank
        // witness. Actual source test is separately gated on the staged bank.
        let mut bin=Vec::new();
        for n in [0f32,0.,0.,1.,0.,0.,0.,0.,1.] {bin.extend(n.to_le_bytes());}
        for n in [0u16,1,2]{bin.extend(n.to_le_bytes());}
        while bin.len()%4!=0{bin.push(0);}
        let mut json=format!(r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"translation":[3,2,1],"children":[1]}},{{"scale":[{transform},1,1],"mesh":0}}],"meshes":[{{"name":"Root","primitives":[{{"attributes":{{"POSITION":0}},"indices":1,"material":0}}]}}],"materials":[{{"name":"Snow"}}],"buffers":[{{"byteLength":44}}],"bufferViews":[{{"buffer":0,"byteOffset":0,"byteLength":36,"target":34962}},{{"buffer":0,"byteOffset":36,"byteLength":6,"target":34963}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,0,1]}},{{"bufferView":1,"componentType":5123,"count":3,"type":"SCALAR"}}]}}"#).into_bytes();
        while json.len()%4!=0{json.push(b' ');}
        let mut glb=Vec::new();
        glb.extend(b"glTF");glb.extend(2u32.to_le_bytes());
        glb.extend((12+8+json.len() as u32+8+bin.len() as u32).to_le_bytes());
        glb.extend((json.len() as u32).to_le_bytes());glb.extend(b"JSON");glb.extend(json);
        glb.extend((bin.len() as u32).to_le_bytes());glb.extend(b"BIN\0");glb.extend(bin);glb
    }
    #[test]
    fn exact_scene_zero_parent_translation_indices_and_material(){
        let rows=parts(&triangle_file(2.)).unwrap();
        assert_eq!(rows.len(),1);assert_eq!(rows[0].mesh_name,"Root");
        assert_eq!(rows[0].material,"Snow");
        assert_eq!(rows[0].triangles().collect::<Vec<_>>(),vec![[
            Vec3::new(3.,2.,1.),Vec3::new(5.,2.,1.),Vec3::new(3.,2.,2.)]]);
        assert!(parts(&triangle_file(-1.)).is_err());
    }
    #[test]
    fn no_unknown_dry_or_overwriting_verified_keys(){
        use crate::layout::VegetationId;
        let binding=ObjectAreaBinding{world_epoch:1,world_profile:2,surface_revision:3};
        let mut bank=FrozenGeometryBank::new(binding);
        let id=DecorId::Vegetation(VegetationId(1));
        assert!(bank.attach_cold(id,42).is_err());
        assert!(bank.attach_recipe_dry(id).is_ok());
        assert!(bank.attach_recipe_dry(id).is_err());
        assert!(bank.cold.is_empty());assert_eq!(bank.dry.len(),1);
    }
}
