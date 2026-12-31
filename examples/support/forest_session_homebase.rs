//! Explicit selected normal Forest Homebase source staging. No sandbox
//! controller, wallet, second FrostSurface or synthetic scene is involved.
//! Central entry must bind the frozen placement bytes in a NEW authority
//! profile and install exactly one owner; old V1-V4/Complete are untouched.
use super::*;
use bevy::{asset::AssetId,math::Affine3A,mesh::{PrimitiveTopology,VertexAttributeValues},
    world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use preview_world_support::{NormalHomebasePlan,NormalBaseVehicleSurface,HOMEBASE_MODEL_PATH,NORMAL_HOMEBASE_MODEL_BYTES,
    NORMAL_HOMEBASE_MODEL_FNV64,BASE_SURFACE_PRIMITIVES,BASE_SURFACE_VERTICES,BASE_SURFACE_TRIANGLES,
    BASE_STATIC_SURFACE_TRIANGLES,BASE_DOOR_SURFACE_TRIANGLES,NativeDoorGroup,NativeDoorKey};
use replica::WorldIdentity;
use global_extended_owner::ExtendedSessionOwner;
use global_vegetation_icicles::owner_tree_bank::VerifiedOwnerTreeBank;
use std::{io::Read as _,sync::Arc,time::SystemTime};
#[path="forest_session_station_cloth.rs"]
pub(super) mod station_cloth;
use station_cloth::StationCloth;
const MAX_VERTICES:usize=500_000;
const MAX_DESCENDANTS:usize=4096;
// The pinned source has 306 GLB primitives. Permit a small importer margin,
// never an unbounded live/source matching pass.
const MAX_PRIMITIVES:usize=512;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
struct BaseFileStamp{bytes:u64,modified:SystemTime}
fn file_stamp(path:&Path)->Result<BaseFileStamp,String>{
    let m=std::fs::metadata(path).map_err(|e|e.to_string())?;
    if !m.is_file(){return Err("selected original Homebase isn't a file".into());}
    Ok(BaseFileStamp{bytes:m.len(),modified:m.modified().map_err(|e|e.to_string())?})
}
#[derive(Clone,Copy)]
struct BaseOriginalPrimitive{mesh:AssetId<Mesh>,material:AssetId<StandardMaterial>,pose:Affine3A,collider:bool}
impl BaseOriginalPrimitive{
    fn same_source(&self,other:&Self)->bool{
        self.mesh==other.mesh&&self.material==other.material&&self.collider==other.collider
            &&propagated_affine_matches(self.pose,other.pose)
    }
}
struct LiveBasePrimitive{entity:Entity,original:BaseOriginalPrimitive}

/// Pin the actual original staged bytes, not a similarly named placeholder
/// scene or geometry of another LOD. Existing independent asset packaging
/// also verifies the Git blob and all original texture dependencies.
fn verify_original(asset_root:&Path)->Result<(PathBuf,BaseFileStamp),String>{
    let root=asset_root.canonicalize().map_err(|e|e.to_string())?;
    let path=root.join(HOMEBASE_MODEL_PATH).canonicalize().map_err(|e|e.to_string())?;
    if !path.starts_with(&root){return Err("selected original Homebase path escapes actual root".into());}
    let before=file_stamp(&path)?;
    let mut input=std::fs::File::open(&path).map_err(|e|format!("{}: {e}",path.display()))?;
    if before.bytes!=NORMAL_HOMEBASE_MODEL_BYTES{
        return Err("normal Homebase original file size differs".into());
    }
    let mut hash=0xcbf29ce484222325_u64;let mut total=0_u64;let mut buffer=[0;64*1024];
    loop{let n=input.read(&mut buffer).map_err(|e|e.to_string())?;if n==0{break;}
        total=total.checked_add(n as u64).ok_or("Homebase byte count overflow")?;
        if total>NORMAL_HOMEBASE_MODEL_BYTES{return Err("normal Homebase file content changed".into());}
        for &b in &buffer[..n]{hash=(hash^u64::from(b)).wrapping_mul(0x100000001b3);}
    }
    if total!=NORMAL_HOMEBASE_MODEL_BYTES||hash!=NORMAL_HOMEBASE_MODEL_FNV64||file_stamp(&path)?!=before{
        return Err("normal Homebase original byte identity differs".into());}
    Ok((path,before))
}
/// Detached preparation: actual plan, original staged file and actual Bevy
/// scene handle only. No entities/support are made before outer validation.
pub(super) struct PreparedNormalHomebase{plan:NormalHomebasePlan,scene:Handle<WorldAsset>,file:PathBuf,stamp:BaseFileStamp}
impl PreparedNormalHomebase{
    pub(super) fn prepare(asset_root:&Path,server:&AssetServer,plan:NormalHomebasePlan)->Result<Self,String>{
        let (file,stamp)=verify_original(asset_root)?;
        let scene=server.load(GltfAssetLabel::Scene(0).from_asset(HOMEBASE_MODEL_PATH));
        Ok(Self{plan,scene,file,stamp})
    }
    pub(super) fn plan(&self)->&NormalHomebasePlan{&self.plan}
    /// Call ONLY from the future explicit selected frozen-profile loader:
    /// the selected bytes must be read back from that already validated
    /// authority identity, not synthesized from this candidate after join.
    pub(super) fn bind_selected(self,world:WorldIdentity,selected_frozen_plan:&[u8])->Result<SelectedNormalHomebase,String>{
        if world.epoch==0||world.profile==0||self.plan.frozen_selection_bytes().as_slice()!=selected_frozen_plan{
            return Err("normal Homebase selected frozen plan/world mismatch".into());
        }
        Ok(SelectedNormalHomebase{world,prepared:self})
    }
}
/// Opaque live installation token from the explicit new frozen selection.
/// No fallback/default can create it from historical session modes.
pub(super) struct SelectedNormalHomebase{world:WorldIdentity,prepared:PreparedNormalHomebase}
#[derive(Component)]
struct NormalHomebaseRoot;
#[derive(Resource)]
pub(super) struct NativeNormalHomebase{
    world:WorldIdentity,plan:NormalHomebasePlan,homebase_selection:Vec<u8>,tree_profile:u64,scene:Handle<WorldAsset>,root:Option<Entity>,
    file:PathBuf,stamp:BaseFileStamp,source_meshes:Vec<BaseOriginalPrimitive>,
    station_vehicle:bool,vehicle_surface:Option<Arc<NormalBaseVehicleSurface>>,
    revealed:bool,ready:bool,visible_confirmed:bool,live_meshes:Vec<LiveBasePrimitive>,
    cloth:Option<StationCloth>,cloth_attempted:bool,
    // Exact current original door primitive poses, not another closed-state map.
    door_poses:BTreeMap<Entity,Affine3A>,
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) enum NormalHomebaseStatus{NotSelected,Loading,Ready}

/// Actual local imported scene anchors and source mesh vertices. Exact
/// metre-scale source points from original GLB, visible bounds from original
/// geometry (not a single guessed box). The original solid cellar remains
/// solid; no old E81 open under-deck space is invented behind its relief.
fn local_pose(w:&World,mut e:Entity)->Option<Affine3A>{
    let mut m=Affine3A::IDENTITY;
    for _ in 0..64{
        if let Some(t)=w.get::<Transform>(e){m=t.compute_affine()*m;}
        match w.get::<ChildOf>(e){Some(p)=>e=p.parent(),None=>return Some(m)}
    }None
}
fn under(w:&World,mut e:Entity,ancestor:Entity)->bool{
    for _ in 0..64{if e==ancestor{return true;}let Some(p)=w.get::<ChildOf>(e)else{return false;};e=p.parent();}false
}
// Exact authored structural GLB mesh inventory, no furniture AABB or
// invented floor. Names/counts are reference metadata only; the actual
// loaded imported triangles below are the collision source.
const BASE_STRUCTURE:[(usize,usize,usize,usize);11]=[
    (0,41,155051,422904),(7,13,39405,130824),
    (1,4,1244,3576),(2,4,1244,3576),(3,4,1244,3576),(4,4,1244,3576),
    (5,4,1260,3576),(6,4,1260,3576),(156,4,1268,3576),
    (29,2,514,1704),(30,3,3297,8232),
];
fn original_mesh_label(server:&AssetServer,id:AssetId<Mesh>)->Result<(usize,usize),String>{
    let path=server.get_path(id).ok_or("actual Homebase source mesh path missing")?;
    if path.source().as_str().is_some()||path.path()!=Path::new(HOMEBASE_MODEL_PATH){return Err("foreign original Homebase primitive path".into());}
    let (mesh,primitive)=path.label().and_then(|s|s.strip_prefix("Mesh")).and_then(|s|s.split_once("/Primitive"))
        .ok_or("actual Homebase source primitive label missing")?;
    Ok((mesh.parse().map_err(|_|"invalid original Homebase mesh index")?,primitive.parse().map_err(|_|"invalid original Homebase primitive index")?))
}
/// Original hidden pot is really a closed 24-vertex/36-index cuboid.
/// Validate transformed original corners, oriented face closure and volume,
/// not a guessed bounding box. Keep actual local bounds for the one solid.
fn verified_pot(data:&Mesh,m:Affine3A,p:&[[f32;3]])->Result<(DVec3,DVec3),String>{
    if data.primitive_topology()!=PrimitiveTopology::TriangleList||p.len()!=24{return Err("actual Homebase pot primitive isn't the original cuboid".into());}
    let indices=data.try_indices().map_err(|_|"actual Homebase pot indices missing")?;
    if indices.len()!=36{return Err("actual Homebase pot original face count differs".into());}
    let vertices:Vec<_>=p.iter().map(|p|m.transform_point3(Vec3::from_array(*p)).as_dvec3()).collect();
    let low=vertices.iter().copied().fold(DVec3::splat(f64::INFINITY),DVec3::min);
    let high=vertices.iter().copied().fold(DVec3::splat(f64::NEG_INFINITY),DVec3::max);
    if vertices.iter().any(|v|!v.is_finite())||!low.cmplt(high).all(){return Err("invalid actual Homebase pot bounds".into());}
    let mut keys=Vec::with_capacity(vertices.len());let mut used=[false;8];
    for &v in &vertices{
        let mut key=0usize;for axis in 0..3{if (v[axis]-low[axis]).abs()<=0.001{}else if (v[axis]-high[axis]).abs()<=0.001{key|=1<<axis;}
            else{return Err("actual Homebase pot has a non-corner vertex".into());}}
        used[key]=true;keys.push(key);
    }
    let ids:Vec<_>=indices.iter().collect();let mut edges=[[0u8;8];8];let mut faces=[0u8;6];let mut volume=0.;let center=(low+high)*0.5;
    for tri in ids.chunks_exact(3){
        if tri.iter().any(|&i|i>=vertices.len()){return Err("actual Homebase pot index out of bounds".into());}
        let [a,b,c]=[tri[0],tri[1],tri[2]];let [ka,kb,kc]=[keys[a],keys[b],keys[c]];
        let [x,y,z]=[vertices[a],vertices[b],vertices[c]];
        if ka==kb||kb==kc||kc==ka||(y-x).cross(z-x).length_squared()<=1e-14{return Err("actual Homebase pot degenerate face".into());}
        let face=(0..3).find(|&axis|{let bit=1<<axis;ka&bit==kb&bit&&kb&bit==kc&bit}).ok_or("actual Homebase pot face isn't an authored side")?;
        faces[2*face+((ka>>face)&1)]+=1;
        for (u,v) in [(ka,kb),(kb,kc),(kc,ka)]{edges[u][v]+=1;}
        volume+=(x-center).dot((y-center).cross(z-center))/6.;
    }
    let expected=(high.x-low.x)*(high.y-low.y)*(high.z-low.z);
    if !used.into_iter().all(|v|v)||faces!=[2;6]||(0..8).any(|a|(a+1..8).any(|b|edges[a][b]!=edges[b][a]||edges[a][b]>1))
        ||!volume.is_finite()||(volume.abs()-expected).abs()>0.002*expected+0.001{return Err("actual Homebase pot isn't a closed oriented original box".into());}
    Ok((low,high))
}
fn source_shape(scene:&WorldAsset,server:&AssetServer,meshes:&Assets<Mesh>,materials:&Assets<StandardMaterial>,station_vehicle:bool)
    ->Result<(Vec<BaseOriginalPrimitive>,Option<Arc<NormalBaseVehicleSurface>>),String>{
    let w=&scene.world;let mut names=w.try_query::<(Entity,&Name)>().ok_or("original Homebase scene has no named anchors")?;
    let exact=[("Ground",Vec3::ZERO),("Model_Deck_Top",Vec3::new(0.,2.8,0.)),
        ("Model_Ramp_Toe",Vec3::new(0.,-0.10325134,-17.)),("Model_Roof_Underside",Vec3::new(0.,5.25,0.)),
        ("Lamp_L",Vec3::new(-2.1,5.175,-2.52)),("Lamp_R",Vec3::new(2.1,5.175,-2.52))];
    for (name,target) in exact{
        let mut rows=names.iter(w).filter(|(_,n)|n.as_str()==name).map(|(e,_)|e);
        let e=rows.next().ok_or_else(||format!("original Homebase missing {name}"))?;
        if rows.next().is_some()||w.get::<Mesh3d>(e).is_some(){return Err(format!("nonunique/nonempty original Homebase anchor {name}"));}
        let p=local_pose(w,e).ok_or("invalid original Homebase anchor ancestry")?.transform_point3(Vec3::ZERO);
        if !p.is_finite()||p.distance(target)>0.015{return Err(format!("original Homebase anchor {name} changed"));}
    }
    for name in ["Haustuer_0","Haustuer_1","Schlafzimmertuer","COL_Lavatopf"]{
        if names.iter(w).filter(|(_,n)|n.as_str()==name).count()!=1{return Err(format!("missing original Homebase joint/collider {name}"));}
    }
    let pot=names.iter(w).find(|(_,n)|n.as_str()=="COL_Lavatopf").map(|(e,_)|e).ok_or("original pot collider missing")?;
    drop(names);
    let mut q=w.try_query::<(Entity,&Mesh3d)>().ok_or("original Homebase mesh query missing")?;
    let mut low=Vec3::splat(f32::INFINITY);let mut high=Vec3::splat(f32::NEG_INFINITY);let mut vertices=0usize;let mut pot_meshes=0usize;
    let mut source=Vec::new();let mut actual_pot=None;
    let mut rows=[(0u64,0usize,0usize);BASE_STRUCTURE.len()];let mut role_primitives=0usize;let mut role_vertices=0usize;
    let mut triangles=if station_vehicle{Vec::with_capacity(BASE_STATIC_SURFACE_TRIANGLES)}else{Vec::new()};
    let mut door_triangles:[Vec<[Vec3;3]>;3]=std::array::from_fn(|_|if station_vehicle{Vec::with_capacity(BASE_DOOR_SURFACE_TRIANGLES)}else{Vec::new()});
    let mut total_triangles=0usize;
    for (entity,mesh) in q.iter(w){
        if source.len()>=MAX_PRIMITIVES{return Err("actual original Homebase primitive bound exceeded".into());}
        let m=local_pose(w,entity).filter(|m|m.is_finite()).ok_or("invalid original Homebase mesh ancestry")?;
        let data=meshes.get(&mesh.0).ok_or("original Homebase mesh not loaded")?;
        let material=w.get::<MeshMaterial3d<StandardMaterial>>(entity).ok_or("original Homebase material handle missing")?.0.id();
        let authored=materials.get(material).ok_or("original Homebase material not loaded")?;
        let collider=under(w,entity,pot);
        if collider&&(!matches!(authored.alpha_mode,AlphaMode::Blend)||authored.base_color.to_linear().alpha.to_bits()!=0.0_f32.to_bits()){
            return Err("original Homebase pot helper no longer transparent collider art".into());}
        source.push(BaseOriginalPrimitive{mesh:mesh.0.id(),material,pose:m,collider});
        let Ok(VertexAttributeValues::Float32x3(p))=data.try_attribute(Mesh::ATTRIBUTE_POSITION)else{return Err("original Homebase has invalid mesh positions".into());};
        vertices=vertices.checked_add(p.len()).ok_or("original Homebase vertex count overflow")?;
        if vertices>MAX_VERTICES{return Err("original Homebase vertex bound exceeded".into());}
        let (mesh_index,primitive)=original_mesh_label(server,mesh.0.id())?;
        if collider{
            if (mesh_index,primitive)!=(28,0)||actual_pot.is_some(){return Err("actual original Homebase transparent pot primitive differs".into());}
            if !p.is_empty(){pot_meshes+=1;}actual_pot=Some(verified_pot(data,m,p)?);
        }
        if station_vehicle{if let Some(role)=BASE_STRUCTURE.iter().position(|r|r.0==mesh_index){
            let (_,count,expected_vertices,expected_indices)=BASE_STRUCTURE[role];let row=&mut rows[role];
            if collider||primitive>=count||row.0&(1u64<<primitive)!=0||p.is_empty()||data.primitive_topology()!=PrimitiveTopology::TriangleList{
                return Err("duplicate or invalid actual original Base structural primitive".into());}
            let indices=data.try_indices().map_err(|_|"actual original Base structural indices missing")?;
            row.0|=1u64<<primitive;row.1=row.1.checked_add(p.len()).ok_or("actual Base structural vertex overflow")?;
            row.2=row.2.checked_add(indices.len()).ok_or("actual Base structural index overflow")?;
            role_primitives+=1;role_vertices+=p.len();
            if row.1>expected_vertices||row.2>expected_indices||indices.len()==0||indices.len()%3!=0
                ||total_triangles+indices.len()/3>BASE_SURFACE_TRIANGLES||role_vertices>BASE_SURFACE_VERTICES||role_primitives>BASE_SURFACE_PRIMITIVES{
                return Err("actual original Base structural source inventory exceeded".into());}
            let target=match mesh_index{5=>&mut door_triangles[0],6=>&mut door_triangles[1],156=>&mut door_triangles[2],_=>&mut triangles};
            let limit=if matches!(mesh_index,5|6|156){BASE_DOOR_SURFACE_TRIANGLES}else{BASE_STATIC_SURFACE_TRIANGLES};
            if target.len()+indices.len()/3>limit{return Err("actual original Base door/static partition inventory exceeded".into());}
            total_triangles+=indices.len()/3;
            let mut it=indices.iter();while let Some(a)=it.next(){
                let b=it.next().ok_or("partial actual Base structural triangle")?;let c=it.next().ok_or("partial actual Base structural triangle")?;
                if [a,b,c].iter().any(|&i|i>=p.len()){return Err("actual Base structural vertex index out of bounds".into());}
                target.push([a,b,c].map(|i|m.transform_point3(Vec3::from_array(p[i]))));
            }
        }}
        for &v in p{let p=m.transform_point3(Vec3::from_array(v));if !p.is_finite(){return Err("invalid original Homebase vertex".into());}low=low.min(p);high=high.max(p);}
    }
    // Coarse safety envelope from actual source GLB metadata (the measured
    // ACCESSOR corner AABB may be conservatively bigger than real vertices).
    // Combined with exact file pin and anchor checks; never used as a collider.
    if pot_meshes!=1||source.len()<=1||vertices==0||!low.is_finite()||!high.is_finite()||low.x< -7.40||low.x> -6.80||high.x<6.80||high.x>7.30
        ||low.y< -0.36||low.y> -0.26||high.y<12.5||high.y>13.55||low.z< -17.15||low.z> -16.96||high.z<7.8||high.z>8.34{
        return Err("original Homebase geometry/collision envelope differs".into());
    }
    let (pot_min,pot_max)=actual_pot.ok_or("actual original Homebase pot surface missing")?;
    let vehicle=if station_vehicle{
        if rows.iter().zip(BASE_STRUCTURE).any(|(actual,(_,count,vertices,indices))|*actual!=((1u64<<count)-1,vertices,indices)){
            return Err("actual original Base structural primitive inventory incomplete".into());}
        Some(Arc::new(NormalBaseVehicleSurface::from_verified_original_partitioned(HOMEBASE_MODEL_PATH,NORMAL_HOMEBASE_MODEL_FNV64,
            role_primitives,role_vertices,triangles,door_triangles,pot_min,pot_max)?))
    }else{None};
    Ok((source,vehicle))
}
fn actual_pose(plan:&NormalHomebasePlan)->BodyPose{
    let f=plan.base().frame;BodyPose{origin:f.origin,x:f.right,y:f.up,z:f.back,scale:Vec3::ONE}
}
/// Exact independently selected original HD network scene identity and
/// role ownership, before any native readiness/presentation or control.
/// Read only the actual installed bridge token and verified asset-root bank;
/// never synthesize identity from the candidate Homebase asset.
fn combined_bank_current(world:&World,root:&Path,owner:Option<&ExtendedSessionOwner>)->bool{
    use global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank;
    world.get_resource::<VerifiedHdFleetModelBank>().is_some_and(|bank|bank.matches_root(root)&&bank.profile_tag().is_some()
        &&owner.is_none_or(|o|o.station_fleet_model_tag()==bank.profile_tag()&&o.station_fleet_model_terms()==bank.frozen_bytes()))
}
/// Exact distinct V17 source. A valid V16 deliberately has no station,
/// Fleet, or industry. No writable authority/resource on either Guest path.
pub(super) fn selected_hd_network_binding<'a>(world:&World,play:&'a NativeSessionPlay)->Option<(WorldIdentity,&'a[u8],u64)>{
    let (identity,plan,tag)=play.bridge.hd_network_scene_selection()?;
    let combined=play.bridge.hd_combined_network_terms();
    if play.bridge.fault().is_some()||play.fatal_visual||play.normal_tree_tag!=Some(tag)
        ||play.bridge.scene_world_identity()!=Some(identity)||play.bridge.network_world()!=Some(identity)
        ||world.get_resource::<VerifiedOwnerTreeBank>().is_none_or(|b|b.profile_tag()!=Some(tag)||!b.matches_root(&play.root)){
        return None;
    }
    match play.bridge.role(){
        SessionRole::Host=>{
            let owner=world.get_resource::<ExtendedSessionOwner>()?;
            if owner.world_identity()!=identity||owner.fault().is_some()||owner.hd_network_scene_selection()!=Some((plan,tag))
                ||play.bridge.economy().is_none_or(|e|e.sandbox()){return None;}
            if let Some((_,station,_))=combined{
                if owner.station_selection().is_none_or(|s|s.frozen_bytes()!=station||!s.matches_plan_bytes(plan))
                    ||owner.fleet_profile().is_none()||owner.industry().is_none()||!combined_bank_current(world,&play.root,Some(owner)){return None;}
            }else if owner.fleet_profile().is_some()||owner.station_selection().is_some()||owner.industry().is_some()
                ||world.contains_resource::<fleet::Fleet>(){return None;}
        },
        SessionRole::Guest=>{
            if world.contains_resource::<ExtendedSessionOwner>()||world.contains_resource::<fleet::Fleet>()||play.bridge.economy().is_some()
                ||combined.is_some()&&!combined_bank_current(world,&play.root,None){return None;}
        },
        SessionRole::Solo=>return None,
    }
    Some((identity,plan,tag))
}
/// Register exact selected live world only. Legacy or Complete never enter
/// this path. The separately salted HD Host/Guest role must pass its exact
/// own original selected token and bank; this is staging, not readiness.
pub(super) fn install_selected(world:&mut World,selected:SelectedNormalHomebase)->Result<(),String>{
    if world.contains_resource::<CompleteHomebase>()||world.contains_resource::<NativeNormalHomebase>(){
        return Err("refuse duplicate original Homebase root".into());
    }
    let play=world.get_resource::<NativeSessionPlay>().ok_or("normal Homebase actual session missing")?;
    let view=world.get_resource::<WorldView>().ok_or("normal Homebase actual terrain missing")?;
    let homebase_selection=selected.prepared.plan.frozen_selection_bytes();
    // Sandbox has a separate real scene-only lifetime and no paid owner;
    // the existing normal/station path still requires its ExtendedSessionOwner.
    let (actual_world,actual_plan,tree_profile,station_vehicle)=if play.bridge.hd_network_scene_selection().is_some(){
        let (identity,plan,tag)=selected_hd_network_binding(world,play).ok_or("actual original HD network Homebase identity absent")?;
        (identity,Some(plan),tag,play.bridge.hd_combined_network_terms().is_some())
    }else if let Some(identity)=play.bridge.hd_sandbox_world(){
        if world.contains_resource::<ExtendedSessionOwner>()||!play.bridge.economy().is_some_and(|e|e.sandbox()){
            return Err("isolated HD Sandbox cannot own an extended station/economy".into());}
        (identity,play.bridge.hd_sandbox_homebase_selection(),play.bridge.hd_sandbox_tree_profile_tag().ok_or("actual HD Sandbox bank tag missing")?,false)
    }else{
        let actual=world.get_resource::<ExtendedSessionOwner>().ok_or("actual selected extended owner missing")?;
        (actual.world_identity(),actual.normal_homebase_selection(),actual.normal_tree_profile_tag().ok_or("normal selected HD capability absent")?,actual.station_selection().is_some())
    };
    if (play.bridge.role()!=SessionRole::Solo&&play.bridge.hd_network_scene_selection().is_none())||play.bridge.scene_world_identity()!=Some(selected.world)
        ||actual_world!=selected.world||actual_plan!=Some(homebase_selection.as_slice())
        ||world.get_resource::<VerifiedOwnerTreeBank>().and_then(VerifiedOwnerTreeBank::profile_tag)!=Some(tree_profile)
        ||play.bridge.fault().is_some()||!selected.prepared.plan.matches(&view.terrain,&view.layout){
        return Err("normal Homebase selected live authority/HD mismatch".into());
    }
    world.insert_resource(NativeNormalHomebase{world:selected.world,plan:selected.prepared.plan,homebase_selection,tree_profile,
        scene:selected.prepared.scene,root:None,file:selected.prepared.file,stamp:selected.prepared.stamp,source_meshes:Vec::new(),
        station_vehicle,vehicle_surface:None,revealed:false,ready:false,visible_confirmed:false,live_meshes:Vec::new(),cloth:None,cloth_attempted:false,door_poses:BTreeMap::new()});Ok(())
}
/// Actual materialized source instance must match the pinned original
/// primitives one-to-one (shared handles and exact neutral structure).
/// Even the intentionally transparent pot collision helper is measured;
/// it is not visible art or an independent hidden ray blocker.
fn contact_meshes(world:&World,root:Entity,source:&[BaseOriginalPrimitive])->Result<Option<Vec<LiveBasePrimitive>>,String>{
    if source.is_empty()||source.len()>MAX_PRIMITIVES{return Err("actual Homebase source primitive seal missing".into());}
    let Some(children)=world.get::<Children>(root)else{return Ok(None);};
    let mut work:Vec<(Entity,bool)>=children.iter().map(|e|(e,false)).collect();
    let mut count=0usize;let mut meshes=Vec::new();let mut used=vec![false;source.len()];let mut pots=0usize;
    let asset_meshes=world.resource::<Assets<Mesh>>();let materials=world.resource::<Assets<StandardMaterial>>();
    while let Some((e,in_pot))=work.pop(){
        count+=1;if count>MAX_DESCENDANTS||work.len()>MAX_DESCENDANTS{return Err("normal Homebase hierarchy bound exceeded".into());}
        let here=world.get::<Name>(e).is_some_and(|n|n.as_str()=="COL_Lavatopf");if here{pots+=1;}
        let collider=in_pot||here;
        if let Some(mesh)=world.get::<Mesh3d>(e){
            if meshes.len()>=source.len(){return Err("normal Homebase has unexpected live primitives".into());}
            if !collider&&!matches!(world.get::<SceneContactTag>(e),Some(SceneContactTag::SolidBlocker|SceneContactTag::SnowSurface(_)|SceneContactTag::ShaderVertexAlpha(_))){return Ok(None);}
            let material=world.get::<MeshMaterial3d<StandardMaterial>>(e).ok_or("actual Homebase live material missing")?.0.id();
            let pose=relative_pose(world,e,root,!collider).ok_or("actual Homebase live source hierarchy differs")?;
            if asset_meshes.get(mesh.0.id()).is_none()||materials.get(material).is_none(){return Ok(None);}
            let actual=BaseOriginalPrimitive{mesh:mesh.0.id(),material,pose,collider};
            let index=source.iter().enumerate().position(|(i,s)|!used[i]&&s.same_source(&actual))
                .ok_or("actual Homebase live mesh/material/neutral pose differs from original")?;
            used[index]=true;meshes.push(LiveBasePrimitive{entity:e,original:actual});
        }
        if let Some(children)=world.get::<Children>(e){work.extend(children.iter().map(|e|(e,collider)));}
    }
    if pots!=1||meshes.len()!=source.len()||used.iter().any(|x|!*x){
        return Err("actual Homebase may not publish a partial/extra original instance".into());}
    Ok(Some(meshes))
}
/// Same current rendered affine, with small bounded f32 propagation
/// tolerance. Shared with the actual station root/mesh proof. A stale
/// floating-origin transform is never a usable interaction/raycast pose.
pub(super) fn propagated_affine_matches(actual:Affine3A,expected:Affine3A)->bool{
    actual.is_finite()&&expected.is_finite()&&actual.translation.distance_squared(expected.translation)<=1e-6
        &&actual.matrix3.x_axis.distance(expected.matrix3.x_axis)<=1e-4
        &&actual.matrix3.y_axis.distance(expected.matrix3.y_axis)<=1e-4
        &&actual.matrix3.z_axis.distance(expected.matrix3.z_axis)<=1e-4
}
fn relative_pose(world:&World,mut e:Entity,root:Entity,require_visible:bool)->Option<Affine3A>{
    let mut a=Affine3A::IDENTITY;
    for _ in 0..64{
        if e==root{return a.is_finite().then_some(a);}
        if require_visible&&world.get::<Visibility>(e)==Some(&Visibility::Hidden){return None;}
        if let Some(t)=world.get::<Transform>(e){a=t.compute_affine()*a;}
        e=world.get::<ChildOf>(e)?.parent();
    }None
}
/// Prepare the exact ordinary Transform hierarchy for one already-confirmed
/// original world-instance root. This is the same parent composition as Bevy's
/// own transform propagation, not a reconstruction from an expected pose.
/// No descendant GlobalTransform is written until the whole bounded graph
/// (including any explicitly verified direct-root generated paid foundation)
/// has been walked, ownership checked and evaluated successfully.
fn plan_owned_scene_rebase(world:&World,root:Entity,mut owned:BTreeSet<Entity>,verified_additions:&[Entity])->Result<Vec<(Entity,GlobalTransform)>,String>{
    if world.get::<ChildOf>(root).is_some(){return Err("owned rebase root unexpectedly parented".into());}
    owned.remove(&root);
    if owned.is_empty()||owned.len()>MAX_DESCENDANTS||verified_additions.len()>MAX_DESCENDANTS{return Err("owned rebase instance membership missing/oversized".into());}
    for &e in verified_additions{
        if e==root{return Err("owned rebase addition may not be root".into());}
        if !owned.contains(&e){
            // Paid V2 adaptive foundation meshes are the only explicitly
            // passed additions; their existing caller validates exact live
            // mesh/source and physical foundation seal before admission.
            if !world.get::<ChildOf>(e).is_some_and(|p|p.parent()==root)||world.get::<Mesh3d>(e).is_none()||world.get::<Children>(e).is_some_and(|c|!c.is_empty()){
                return Err("foreign non-instance owned rebase addition".into());
            }
            owned.insert(e);
        }
    }
    if owned.len()>MAX_DESCENDANTS{return Err("owned rebase complete membership bound exceeded".into());}
    let mut allowed=owned;allowed.insert(root);
    let mut visited=BTreeSet::new();
    let mut work=vec![(root,None::<(Entity,GlobalTransform)>,0usize)];
    let mut rows=Vec::with_capacity(allowed.len());
    while let Some((e,parent,depth))=work.pop(){
        if depth>64||!allowed.contains(&e)||!visited.insert(e)||visited.len()>MAX_DESCENDANTS+1{
            return Err("foreign/cyclic/oversized owned rebase hierarchy".into());
        }
        if let Some((p,_))=parent.as_ref(){
            if !world.get::<ChildOf>(e).is_some_and(|c|c.parent()==*p){return Err("owned rebase parent/child relation differs".into());}
        }
        let local=*world.get::<Transform>(e).ok_or("actual owned rebase local Transform missing")?;
        let old=world.get::<GlobalTransform>(e).ok_or("actual owned rebase GlobalTransform missing")?;
        if !local.compute_affine().is_finite()||!old.affine().is_finite(){return Err("non-finite actual owned rebase transform".into());}
        let global=parent.map_or_else(||GlobalTransform::from(local),|(_,p)|p.mul_transform(local));
        if !global.affine().is_finite(){return Err("non-finite composed owned rebase transform".into());}
        // Every actual child must be an original instance or explicitly
        // sealed generated addition; an unknown sibling/foreign subtree may
        // never be moved by this private rebase operation.
        if let Some(children)=world.get::<Children>(e){
            for child in children.iter(){
                if !allowed.contains(&child)||work.len()>MAX_DESCENDANTS{return Err("foreign owned rebase child".into());}
                work.push((child,Some((e,global)),depth+1));
            }
        }
        rows.push((e,global));
    }
    if visited!=allowed{return Err("owned rebase instance subtree incomplete".into());}
    Ok(rows)
}
fn publish_owned_scene_rebase(world:&mut World,rows:Vec<(Entity,GlobalTransform)>){
    // Exclusive world access; all rows/components already preflighted. No
    // entity/hierarchy/asset/visibility writes and no unrelated global pass.
    for (e,global) in rows{world.get_mut::<GlobalTransform>(e).expect("preflighted owned rebase GlobalTransform").set_if_neq(global);}
}
/// Caller must have validated the actual bound, visible-confirmed source root
/// and installed its real current LocalFrame Transform; initial materialization
/// still uses ordinary Bevy propagation. The original source/neutral/contact
/// presentation checks remain mandatory *after* this owned propagation.
pub(super) fn propagate_owned_scene_rebase(world:&mut World,root:Entity)->Result<(),String>{
    propagate_owned_scene_rebase_with_additions(world,root,&[])
}
pub(super) fn propagate_owned_scene_rebase_with_additions(world:&mut World,root:Entity,verified_additions:&[Entity])->Result<(),String>{
    let instance=**world.get::<WorldInstance>(root).ok_or("actual owned rebase WorldInstance missing")?;
    let spawner=world.get_resource::<WorldInstanceSpawner>().ok_or("actual owned rebase spawner missing")?;
    if !spawner.instance_is_ready(instance){return Err("actual owned rebase instance not ready".into());}
    let owned=spawner.iter_instance_entities(instance).take(MAX_DESCENDANTS+1).collect();
    let rows=plan_owned_scene_rebase(world,root,owned,verified_additions)?;
    publish_owned_scene_rebase(world,rows);
    Ok(())
}

fn base_root_current(world:&World,s:&NativeNormalHomebase,root:Entity)->bool{
    let expected=actual_pose(&s.plan);
    world.get::<NormalHomebaseRoot>(root).is_some()&&world.get::<SolidSceneRoot>(root).is_some()
        &&world.get::<ChildOf>(root).is_none()&&world.get::<WorldAssetRoot>(root).is_some_and(|asset|asset.0==s.scene)
        &&world.get::<BodyPose>(root).is_some_and(|p|p.origin==expected.origin&&p.x==expected.x&&p.y==expected.y&&p.z==expected.z&&p.scale==expected.scale)
        &&world.get::<Visibility>(root)==Some(&if s.revealed{Visibility::Inherited}else{Visibility::Hidden})
}
/// False means current transform/visibility propagation has not settled;
/// real already-confirmed entity, tag, materialized hierarchy or visibility
/// loss is an error. Rebase alone must never be treated as disappeared art.
fn base_presentation_current(world:&World,s:&NativeNormalHomebase,root:Entity,frame:LocalFrame)->Result<bool,String>{
    if !base_root_current(world,s,root)||s.live_meshes.is_empty()||s.live_meshes.len()!=s.source_meshes.len()
        ||file_stamp(&s.file).ok()!=Some(s.stamp)||!world.get_resource::<Assets<WorldAsset>>().is_some_and(|a|a.get(&s.scene).is_some())
        ||s.station_vehicle!=s.vehicle_surface.is_some(){
        return Err("actual normal Homebase original file/root/meshes lost".into());}
    let root_pose=actual_pose(&s.plan).transform(frame).compute_affine();
    if !world.get::<Transform>(root).is_some_and(|t|propagated_affine_matches(t.compute_affine(),root_pose)){
        return Err("normal Homebase local root placement changed".into());
    }
    let mut pending=false;
    let check_global=|e:Entity,expected:Affine3A|->Result<bool,String>{
        match world.get::<GlobalTransform>(e){
            Some(g) if g.affine().is_finite()=>Ok(propagated_affine_matches(g.affine(),expected)),
            None if !s.visible_confirmed=>Ok(false),
            _=>Err("actual normal Homebase propagated transform lost".into()),
        }
    };
    pending|=!check_global(root,root_pose)?;
    if world.get::<InheritedVisibility>(root)!=Some(&InheritedVisibility::VISIBLE){
        if s.visible_confirmed{return Err("normal Homebase visible root disappeared".into());}pending=true;
    }
    let meshes=world.get_resource::<Assets<Mesh>>().ok_or("actual normal Base mesh assets unavailable")?;
    let materials=world.get_resource::<Assets<StandardMaterial>>().ok_or("actual normal Base material assets unavailable")?;
    for live in &s.live_meshes{
        let e=live.entity;let original=&live.original;
        if !world.get::<Mesh3d>(e).is_some_and(|m|m.0.id()==original.mesh)||meshes.get(original.mesh).is_none()
            ||!world.get::<MeshMaterial3d<StandardMaterial>>(e).is_some_and(|m|m.0.id()==original.material)||materials.get(original.material).is_none(){
            return Err("actual normal Homebase original live mesh/material handle changed".into());}
        let local=relative_pose(world,e,root,!original.collider).ok_or("normal Homebase original mesh hierarchy changed")?;
        // The entire original neutral seal remains immutable. Only the exact
        // locally owned and already admitted cloth may supply its independently
        // computed dynamic pose; every structural/COL/other node is identical.
        let cloth_pose=if original.collider{None}else{
            s.cloth.as_ref().map(|cloth|cloth.expected_pose(world,root,e,original.pose)).transpose()?.flatten()
        };
        let door_pose=state_door_pose(s,e,original);
        if cloth_pose.is_some()&&door_pose.is_some()||!propagated_affine_matches(local,door_pose.or(cloth_pose).unwrap_or(original.pose)){
            return Err("normal Homebase original neutral/owned cloth/door structural pose changed".into());
        }
        if original.collider{
            if world.get::<Visibility>(e)!=Some(&Visibility::Hidden)||world.get::<SceneContactTag>(e)!=Some(&SceneContactTag::Ignore){
                return Err("normal Homebase transparent original pot helper became a visible/ray collider".into());}
            // Its actual physical blocker is the measured original Homebase
            // support; this transparent render primitive is explicitly inert.
            if world.get::<InheritedVisibility>(e)==Some(&InheritedVisibility::VISIBLE){pending=true;}
        }else{
            if !matches!(world.get::<SceneContactTag>(e),Some(SceneContactTag::SolidBlocker|SceneContactTag::SnowSurface(_)|SceneContactTag::ShaderVertexAlpha(_))){
                return Err("normal Homebase visible original contact tag lost".into());}
            if world.get::<InheritedVisibility>(e)!=Some(&InheritedVisibility::VISIBLE){
                if s.visible_confirmed{return Err("normal Homebase visible mesh disappeared".into());}pending=true;
            }
        }
        pending|=!check_global(e,root_pose*door_pose.or(cloth_pose).unwrap_or(local))?;
    }
    Ok(!pending)
}
fn state_door_pose(s:&NativeNormalHomebase,e:Entity,original:&BaseOriginalPrimitive)->Option<Affine3A>{
    (!original.collider).then(||s.door_poses.get(&e).copied()).flatten()
}
/// Actual ready root and immutable original structural seal, not a second
/// door state. The support transaction supplies the exact current group.
pub(super) fn prepare_door_art(world:&World,play:&NativeSessionPlay,group:NativeDoorGroup,frame:LocalFrame)->Option<native_doors::DoorArt>{
    let state=world.get_resource::<NativeNormalHomebase>()?;
    let root=state.root?;
    if !state.ready||!state.revealed||!state.visible_confirmed||!binding_current(world,state,&play.bridge)
        ||state.world.epoch!=group.world.epoch||state.world.profile!=group.world.profile
        ||!base_presentation_current(world,state,root,frame).ok()?{return None;}
    let plan=native_doors::prepare_art(world,root,root,HOMEBASE_MODEL_PATH,group,frame,true,!group.closed)?;
    if !plan.mesh_poses.keys().all(|e|state.live_meshes.iter().any(|m|m.entity==*e&&!m.original.collider)){return None;}
    Some(plan)
}
pub(super) fn publish_door_art(world:&mut World,group:NativeDoorGroup,plan:native_doors::DoorArt){
    world.resource_scope(|world,mut state:Mut<NativeNormalHomebase>|{
        debug_assert_eq!(state.root,Some(plan.root));
        let applied=plan.publish(world);
        if group.closed{for e in applied.keys(){state.door_poses.remove(e);}}
        else{state.door_poses.extend(applied);}
    });
}
fn binding_current_with_owner(world:&World,s:&NativeNormalHomebase,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner)->bool{
    if let Some((id,plan,tag))=bridge.hd_network_scene_selection(){
        let role_ok=if let Some((_,station,_))=bridge.hd_combined_network_terms(){
            use global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank;
            s.station_vehicle&&owner.station_selection().is_some_and(|v|v.frozen_bytes()==station&&v.matches_plan_bytes(plan))
                &&owner.fleet_profile().is_some()&&owner.industry().is_some()
                &&world.get_resource::<VerifiedHdFleetModelBank>().is_some_and(|b|b.profile_tag().is_some()
                    &&owner.station_fleet_model_tag()==b.profile_tag()&&owner.station_fleet_model_terms()==b.frozen_bytes())
        }else{!s.station_vehicle&&owner.station_selection().is_none()&&owner.fleet_profile().is_none()
            &&owner.industry().is_none()&&!world.contains_resource::<fleet::Fleet>()};
        return role_ok&&bridge.role()==SessionRole::Host&&id==s.world&&plan==s.homebase_selection.as_slice()&&tag==s.tree_profile
            &&bridge.fault().is_none()&&owner.world_identity()==id&&owner.fault().is_none()
            &&owner.hd_network_scene_selection()==Some((plan,tag))
            &&world.get_resource::<VerifiedOwnerTreeBank>().and_then(VerifiedOwnerTreeBank::profile_tag)==Some(tag);
    }
    bridge.role()==SessionRole::Solo&&bridge.extended_world_identity()==Some(s.world)&&bridge.fault().is_none()
        &&owner.world_identity()==s.world&&owner.fault().is_none()
        &&owner.normal_homebase_selection()==Some(s.homebase_selection.as_slice())&&owner.normal_tree_profile_tag()==Some(s.tree_profile)
        &&owner.station_selection().is_some()==s.station_vehicle
        &&world.get_resource::<VerifiedOwnerTreeBank>().and_then(VerifiedOwnerTreeBank::profile_tag)==Some(s.tree_profile)
}
fn binding_current(world:&World,s:&NativeNormalHomebase,bridge:&GlobalSessionBridge)->bool{
    if bridge.hd_network_scene_selection().is_some(){
        let Some(play)=world.get_resource::<NativeSessionPlay>()else{return false;};
        return std::ptr::eq(bridge,&play.bridge)&&s.station_vehicle==bridge.hd_combined_network_terms().is_some()
            &&selected_hd_network_binding(world,play).is_some_and(|(id,plan,tag)|
                id==s.world&&plan==s.homebase_selection.as_slice()&&tag==s.tree_profile);
    }
    if bridge.hd_sandbox_world().is_some(){
        bridge.role()==SessionRole::Solo&&bridge.hd_sandbox_world()==Some(s.world)&&bridge.scene_world_identity()==Some(s.world)
            &&bridge.fault().is_none()&&bridge.economy().is_some_and(|e|e.sandbox())&&!world.contains_resource::<ExtendedSessionOwner>()
            &&!s.station_vehicle&&bridge.hd_sandbox_homebase_selection()==Some(s.homebase_selection.as_slice())
            &&bridge.hd_sandbox_tree_profile_tag()==Some(s.tree_profile)
            &&world.get_resource::<VerifiedOwnerTreeBank>().and_then(VerifiedOwnerTreeBank::profile_tag)==Some(s.tree_profile)
    }else{world.get_resource::<ExtendedSessionOwner>().is_some_and(|owner|binding_current_with_owner(world,s,bridge,owner))}
}
/// Called after every actual `mirror_native_support` and before any allowed
/// movement/heat. Keep the staging root hidden until the original geometry
/// and actual loaded scene tags are ready; then wait one visibility phase
/// before installing real support. No invisible floor while loading/faulted.
pub(super) fn sync(world:&mut World,view:&mut WorldView,frame:LocalFrame)->Result<NormalHomebaseStatus,String>{
    if !world.contains_resource::<NativeNormalHomebase>(){return Ok(NormalHomebaseStatus::NotSelected);}
    world.resource_scope(|world,mut state:Mut<NativeNormalHomebase>|{
        let result=(||->Result<NormalHomebaseStatus,String>{
            let play=world.get_resource::<NativeSessionPlay>().ok_or("normal Homebase session disappeared")?;
            if !binding_current(world,&state,&play.bridge)||!state.plan.matches(&view.terrain,&view.layout)||world.contains_resource::<CompleteHomebase>(){
                return Err("normal Homebase live world changed".into());
            }
            let loaded=world.resource::<AssetServer>().is_loaded_with_dependencies(state.scene.id());
            if !loaded{
                if state.visible_confirmed{return Err("loaded normal Homebase source disappeared".into());}
                return Ok(NormalHomebaseStatus::Loading);
            }
            let pose=actual_pose(&state.plan);
            if state.root.is_none(){
                if file_stamp(&state.file)?!=state.stamp{return Err("actual original Homebase changed after pinned staging".into());}
                let original=world.resource::<Assets<WorldAsset>>().get(&state.scene).ok_or("loaded original Homebase scene missing")?;
                let (source,vehicle)=source_shape(original,world.resource::<AssetServer>(),world.resource::<Assets<Mesh>>(),world.resource::<Assets<StandardMaterial>>(),state.station_vehicle)?;
                state.source_meshes=source;state.vehicle_surface=vehicle;
                let root=world.spawn((Name::new("Tatsaechliche normale Homebase"),NormalHomebaseRoot,SolidSceneRoot,
                    pose.transform(frame),pose,WorldAssetRoot(state.scene.clone()),Visibility::Hidden)).id();
                state.root=Some(root);return Ok(NormalHomebaseStatus::Loading);
            }
            let root=state.root.ok_or("normal Homebase root missing")?;
            if !base_root_current(world,&state,root){return Err("normal Homebase root lost original identity/collision tag".into());}
            let ready=world.get::<WorldInstance>(root).is_some_and(|id|world.resource::<WorldInstanceSpawner>().instance_is_ready(**id));
            let next=pose.transform(frame);
            let changed=world.get::<Transform>(root).is_none_or(|old|*old!=next);
            let needs_propagation=state.visible_confirmed&&(changed||world.get::<GlobalTransform>(root)
                .is_none_or(|old|!propagated_affine_matches(old.affine(),next.compute_affine())));
            world.get_mut::<Transform>(root).ok_or("actual normal Homebase local root Transform missing")?.set_if_neq(next);
            if !ready{if state.visible_confirmed{return Err("normal Homebase instance no longer ready".into());}return Ok(NormalHomebaseStatus::Loading);}
            if needs_propagation{propagate_owned_scene_rebase(world,root)?;}
            if !state.revealed{
                let Some(meshes)=contact_meshes(world,root,&state.source_meshes)?else{return Ok(NormalHomebaseStatus::Loading);};
                for live in &meshes{if live.original.collider{world.entity_mut(live.entity).insert((Visibility::Hidden,SceneContactTag::Ignore));}}
                state.live_meshes=meshes;
                world.entity_mut(root).insert(Visibility::Inherited);state.revealed=true;
                return Ok(NormalHomebaseStatus::Loading);
            }
            if !base_presentation_current(world,&state,root,frame)?{return Ok(NormalHomebaseStatus::Loading);}
            // Every support mirror gets the same actual selected original
            // base. The pure side-yard proof is NOT an installed wing.
            view.support.install_normal_homebase(&view.terrain,&view.layout,&state.plan)?;
            if state.station_vehicle{let actual=state.vehicle_surface.as_ref().ok_or("actual selected Base structural vehicle surface unavailable")?;
                view.support.install_normal_base_vehicle_surface(&state.plan,actual)?;}
            // If a currently selected closed door's root has actually been
            // rebuilt, reapply exactly the immutable source group before
            // returning the installed support as usable again.
            for key in [NativeDoorKey::BaseFront,NativeDoorKey::BaseBedroom]{
                if let Some(group)=view.support.native_door_group(key).filter(|g|g.closed){
                    // The current structural seal already proved every live
                    // applied mesh. Only rebind a newly materialized group.
                    let expected=if key==NativeDoorKey::BaseFront{8}else{4};
                    let count=state.live_meshes.iter().filter(|m|state.door_poses.contains_key(&m.entity)
                        &&original_mesh_label(world.resource::<AssetServer>(),m.original.mesh).is_ok_and(|(mesh,_)|
                            if key==NativeDoorKey::BaseFront{matches!(mesh,5|6)}else{mesh==156})).count();
                    if count==expected{continue;}
                    if count!=0{return Err("partial actual original Base door lease".into());}
                    let plan=native_doors::prepare_art(world,root,root,HOMEBASE_MODEL_PATH,group,frame,false,true)
                        .ok_or("actual closed original Base door could not be rebound")?;
                    if plan.mesh_poses.len()!=expected{return Err("actual original Base rebound door primitive count differs".into());}
                    state.door_poses.extend(plan.publish(world));
                }
            }
            state.ready=true;state.visible_confirmed=true;
            // Bind once, only after the actual originally verified visible
            // model and its exact original physical support are admitted.
            if !state.cloth_attempted{
                state.cloth_attempted=true;
                let cloth=StationCloth::bind(world,root,HOMEBASE_MODEL_PATH,pose.transform(frame).compute_affine(),
                    |entity,mesh,material,neutral|state.live_meshes.iter().any(|m|m.entity==entity&&!m.original.collider
                        &&m.original.mesh==mesh&&m.original.material==material&&propagated_affine_matches(m.original.pose,neutral)));
                if cloth.is_none(){eprintln!("E255_CLOTH original Homebase fabric unavailable; keeping neutral original");}
                state.cloth=cloth;
            }
            Ok(NormalHomebaseStatus::Ready)
        })();
        if !matches!(&result,Ok(NormalHomebaseStatus::Ready)){
            let cleared=view.support.clear_normal_homebase(&state.plan);state.ready=false;
            if result.is_err()||cleared.is_err(){
                if let Some(root)=state.root.filter(|r|world.get_entity(*r).is_ok()){
                    if (state.cloth.is_some()||!state.door_poses.is_empty())&&world.get::<NormalHomebaseRoot>(root).is_some()
                        &&world.get::<WorldAssetRoot>(root).is_some_and(|a|a.0==state.scene){
                        // Never re-seal an old dynamic cloth as a new neutral
                        // original. Retire only our own original scene; any
                        // fresh staging must pass the complete neutral source
                        // proof again, with no concurrent duplicate root.
                        let _=world.despawn(root);state.root=None;state.cloth=None;
                        state.cloth_attempted=false;state.visible_confirmed=false;state.door_poses.clear();
                    }else{world.entity_mut(root).insert(Visibility::Hidden);}
                }
                state.revealed=false;state.live_meshes.clear();
            }
            cleared?;
        }
        result
    })
}
/// Drive the one actual admitted Homebase original's fabric from the current
/// native presentation owner. No current wind/phase means neutral rest; no
/// current selected scene/propagation means no mutation and no new permit.
/// A later native visual hook must invoke this after the true scene/transform
/// phase; the original live readiness observes the same stored pose.
pub(super) fn drive_cloth(world:&mut World,input:Option<(u64,&global_living_nature::LivingNatureInput<'_>)>)->Result<bool,String>{
    if !world.contains_resource::<NativeNormalHomebase>(){return Ok(false);}
    world.resource_scope(|world,mut state:Mut<NativeNormalHomebase>|{
        if !state.ready||!state.visible_confirmed||!state.revealed||state.cloth.is_none(){return Ok(false);}
        let Some(root)=state.root else{return Ok(false);};
        let Some(play)=world.get_resource::<NativeSessionPlay>()else{return Ok(false);};
        let Some(frame)=world.get_resource::<Pilot>().map(|p|p.frame)else{return Ok(false);};
        if !binding_current(world,&state,&play.bridge)||!base_root_current(world,&state,root){return Ok(false);}
        let accepted=input.filter(|(seed,i)|*seed==play.bridge.profile().identity().seed
            &&i.frame==frame&&!play.fatal_visual&&!play.shop&&!play.bridge.station_solo_pending()
            &&play.history_ready&&play.snow_ready&&play.object_scene_frame==Some(frame)&&play.object_stamp.is_some()
            &&play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())==play.object_stamp
            &&play.bridge.confirmed_world_time().is_some_and(|t|
                (t.phase_tick as f64/f64::from(global_world_time::WORLD_TICK_HZ)-i.visual_time_s).abs()<=1e-8));
        let root_pose=actual_pose(&state.plan).transform(frame).compute_affine();
        state.cloth.as_mut().expect("checked owned actual base cloth").drive(world,root,root_pose,accepted)
    })
}
/// Read-only bounded optical evidence. The geometry/paid owners remain
/// authoritative and publish neither an extra collider nor a weather state.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) struct OriginalRoofSource{pub root:Entity,pub scene:AssetId<WorldAsset>,pub world:WorldIdentity}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) struct OriginalRoofPrimitive{pub entity:Entity,pub mesh:AssetId<Mesh>,pub material:AssetId<StandardMaterial>,pub pose:Affine3A}
pub(super) fn roof_asset_path<A:bevy::asset::Asset>(server:&AssetServer,id:AssetId<A>,path:&str,label:impl FnOnce(&str)->bool)->bool{
    server.get_path(id).is_some_and(|p|p.source().as_str().is_none()&&p.path()==Path::new(path)&&p.label().is_some_and(label))
}
/// Exact visible original roof group and pinned neutral primitive. The
/// selected materials are structural opaque art, never a hidden COL, glass,
/// moving cloth, lamp, icicle or alpha-decorated weather receiver.
pub(super) fn roof_primitive(world:&World,source:OriginalRoofSource,path:&str,e:Entity,mesh:AssetId<Mesh>,
    material:AssetId<StandardMaterial>,pose:Affine3A,art:&str,parent:&str,mesh_index:usize,primitives:&[usize])->Option<OriginalRoofPrimitive>{
    let art_entity=world.get::<ChildOf>(e)?.parent();let art_parent=world.get::<ChildOf>(art_entity)?.parent();
    if world.get::<Name>(art_entity)?.as_str()!=art||world.get::<Name>(art_parent)?.as_str()!=parent
        ||world.get::<Mesh3d>(e)?.0.id()!=mesh||world.get::<MeshMaterial3d<StandardMaterial>>(e)?.0.id()!=material
        ||world.get::<SceneContactTag>(e)!=Some(&SceneContactTag::SolidBlocker)
        ||world.get::<InheritedVisibility>(e)!=Some(&InheritedVisibility::VISIBLE){return None;}
    let current=relative_pose(world,e,source.root,true)?;
    if !propagated_affine_matches(current,pose)||!propagated_affine_matches(world.get::<GlobalTransform>(e)?.affine(),
        world.get::<GlobalTransform>(source.root)?.affine()*pose){return None;}
    let server=world.get_resource::<AssetServer>()?;
    if !roof_asset_path(server,mesh,path,|label|primitives.iter().any(|i|label==format!("Mesh{mesh_index}/Primitive{i}")))
        ||!roof_asset_path(server,material,path,|label|label.starts_with("Material")&&label.ends_with("/std")){
        return None;
    }
    let actual=world.get_resource::<Assets<StandardMaterial>>()?.get(material)?;
    if !matches!(actual.alpha_mode,AlphaMode::Opaque)||actual.specular_transmission!=0.
        ||world.get_resource::<Assets<Mesh>>()?.get(mesh)?.primitive_topology()!=PrimitiveTopology::TriangleList{return None;}
    Some(OriginalRoofPrimitive{entity:e,mesh,material,pose})
}
/// Revalidate the actual selected source owner at consumption as well as
/// at the previous PostUpdate triangle proof. No replay across teardown or
/// loss of the current original/world/HD selection.
pub(super) fn weather_roof_owner_current(state:&NativeNormalHomebase,source:OriginalRoofSource,candidate:preview_world_support::OriginalShelterCandidate,
    bridge:&GlobalSessionBridge,owner:Option<&ExtendedSessionOwner>,bank:Option<&VerifiedOwnerTreeBank>)->bool{
    use preview_world_support::OriginalShelterKind;
    if candidate.kind!=OriginalShelterKind::NormalBase||candidate.source_path!=HOMEBASE_MODEL_PATH
        ||candidate.source_fnv64!=NORMAL_HOMEBASE_MODEL_FNV64||candidate.frame!=state.plan.base().frame
        ||source.world!=state.world||bridge.scene_world_identity()!=Some(state.world)||bridge.role()!=SessionRole::Solo
        ||bridge.fault().is_some()||state.root!=Some(source.root)||state.scene.id()!=source.scene
        ||!state.ready||!state.visible_confirmed||!state.revealed||bank.and_then(VerifiedOwnerTreeBank::profile_tag)!=Some(state.tree_profile){return false;}
    if bridge.hd_sandbox_world().is_some(){
        owner.is_none()&&!state.station_vehicle&&bridge.hd_sandbox_world()==Some(state.world)
            &&bridge.economy().is_some_and(|e|e.sandbox())&&bridge.hd_sandbox_homebase_selection()==Some(state.homebase_selection.as_slice())
            &&bridge.hd_sandbox_tree_profile_tag()==Some(state.tree_profile)
    }else{
        bridge.extended_world_identity()==Some(state.world)&&owner.is_some_and(|o|o.world_identity()==state.world&&o.fault().is_none()
            &&o.normal_homebase_selection()==Some(state.homebase_selection.as_slice())&&o.normal_tree_profile_tag()==Some(state.tree_profile)
            &&o.station_selection().is_some()==state.station_vehicle)
    }
}
pub(super) fn weather_roof_source(world:&World,candidate:preview_world_support::OriginalShelterCandidate,frame:LocalFrame)->Option<OriginalRoofSource>{
    use preview_world_support::OriginalShelterKind;
    let state=world.get_resource::<NativeNormalHomebase>()?;let play=world.get_resource::<NativeSessionPlay>()?;
    let root=state.root?;let actual_pose=actual_pose(&state.plan).transform(frame).compute_affine();
    if candidate.kind!=OriginalShelterKind::NormalBase||candidate.source_path!=HOMEBASE_MODEL_PATH
        ||candidate.source_fnv64!=NORMAL_HOMEBASE_MODEL_FNV64||candidate.frame!=state.plan.base().frame
        ||!state.ready||!state.visible_confirmed||!state.revealed||!binding_current(world,state,&play.bridge)
        ||!base_root_current(world,state,root)||world.get::<InheritedVisibility>(root)!=Some(&InheritedVisibility::VISIBLE)
        ||!propagated_affine_matches(world.get::<GlobalTransform>(root)?.affine(),actual_pose)
        ||file_stamp(&state.file).ok()!=Some(state.stamp){return None;}
    let server=world.get_resource::<AssetServer>()?;
    if !server.is_loaded_with_dependencies(state.scene.id())||!roof_asset_path(server,state.scene.id(),candidate.source_path,|l|l=="Scene0")
        ||!world.get_resource::<WorldInstanceSpawner>()?.instance_is_ready(**world.get::<WorldInstance>(root)?){return None;}
    Some(OriginalRoofSource{root,scene:state.scene.id(),world:state.world})
}
pub(super) fn weather_roof_primitives(world:&World,source:OriginalRoofSource,only:Option<Entity>)->Vec<OriginalRoofPrimitive>{
    let Some(state)=world.get_resource::<NativeNormalHomebase>().filter(|s|s.root==Some(source.root)&&s.scene.id()==source.scene&&s.world==source.world)else{return Vec::new();};
    state.live_meshes.iter().filter(|p|!p.original.collider&&only.is_none_or(|e|e==p.entity)).filter_map(|p|
        roof_primitive(world,source,HOMEBASE_MODEL_PATH,p.entity,p.original.mesh,p.original.material,p.original.pose,
            "Art / Dach","Dach",7,&[0,1,2,3,4])).collect()
}
/// Read-only actual original base availability. A future paid wing quote
/// still requires actual imported/post/sweep/occupancy proof at this site.
pub(super) fn ready_plan<'a>(world:&'a World,bridge:&GlobalSessionBridge)->Option<&'a NormalHomebasePlan>{
    if bridge.hd_network_scene_selection().is_some(){
        let play=world.get_resource::<NativeSessionPlay>()?;
        return if std::ptr::eq(bridge,&play.bridge){ready_plan_network(world,play)}else{None};
    }
    if bridge.hd_sandbox_world().is_none(){return ready_plan_with_owner(world,bridge,world.get_resource::<ExtendedSessionOwner>()?);}
    let state=world.get_resource::<NativeNormalHomebase>()?;let root=state.root?;let frame=world.get_resource::<Pilot>()?.frame;
    (state.ready&&binding_current(world,state,bridge)
        &&world.get_resource::<AssetServer>().is_some_and(|server|server.is_loaded_with_dependencies(state.scene.id()))
        &&world.get::<WorldInstance>(root).is_some_and(|id|world.get_resource::<WorldInstanceSpawner>().is_some_and(|s|s.instance_is_ready(**id)))
        &&base_presentation_current(world,state,root,frame).ok()==Some(true)).then_some(&state.plan)
}
/// Same exact original selected network source even while the actual
/// NativeSessionPlay is exclusively scoped out of World for dispatch.
pub(super) fn ready_plan_network<'a>(world:&'a World,play:&NativeSessionPlay)->Option<&'a NormalHomebasePlan>{
    ready_plan_network_in_view(world,play,world.get_resource::<WorldView>()?)
}
/// Exact same readiness when native has exclusively scoped its one WorldView.
pub(super) fn ready_plan_network_in_view<'a>(world:&'a World,play:&NativeSessionPlay,view:&WorldView)->Option<&'a NormalHomebasePlan>{
    let (identity,plan,tag)=selected_hd_network_binding(world,play)?;
    let state=world.get_resource::<NativeNormalHomebase>()?;let root=state.root?;let frame=world.get_resource::<Pilot>()?.frame;
    (state.world==identity&&state.homebase_selection.as_slice()==plan&&state.tree_profile==tag
        &&state.station_vehicle==play.bridge.hd_combined_network_terms().is_some()
        &&state.plan.matches(&view.terrain,&view.layout)&&state.ready&&state.visible_confirmed&&state.revealed
        &&file_stamp(&state.file).ok()==Some(state.stamp)
        &&world.get_resource::<AssetServer>().is_some_and(|server|server.is_loaded_with_dependencies(state.scene.id()))
        &&world.get::<WorldInstance>(root).is_some_and(|id|world.get_resource::<WorldInstanceSpawner>().is_some_and(|s|s.instance_is_ready(**id)))
        &&base_presentation_current(world,state,root,frame).ok()==Some(true)).then_some(&state.plan)
}
/// The same actual readiness for a real owner borrowed out of the World
/// through exclusive resource_scope. No fake second owner or resource
/// lookup can bypass that scoped authority, and no global pose lag is Ready.
pub(super) fn ready_plan_with_owner<'a>(world:&'a World,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner)->Option<&'a NormalHomebasePlan>{
    let state=world.get_resource::<NativeNormalHomebase>()?;let root=state.root?;let frame=world.get_resource::<Pilot>()?.frame;
    (state.ready&&binding_current_with_owner(world,state,bridge,owner)
        &&world.get_resource::<AssetServer>().is_some_and(|server|server.is_loaded_with_dependencies(state.scene.id()))
        &&world.get::<WorldInstance>(root).is_some_and(|id|world.get_resource::<WorldInstanceSpawner>().is_some_and(|s|s.instance_is_ready(**id)))
        &&base_presentation_current(world,state,root,frame).ok()==Some(true)).then_some(&state.plan)
}
/// Immutable reservation of the actual selected Station plan, also while
/// its owner is exclusively scoped out or the current render is rebasing.
/// This does NOT prove visible geometry, a purchase, or physical support.
/// Both the live Industry and Robot admission consume this same original
/// world-bound footprint; the detached checkpoint uses its exact plan.
pub(super) fn selected_station_reservation<'a>(world:&'a World,bridge:&GlobalSessionBridge)->Option<&'a NormalHomebasePlan>{
    let state=world.get_resource::<NativeNormalHomebase>()?;let view=world.get_resource::<WorldView>()?;
    let combined=bridge.role()==SessionRole::Host&&bridge.hd_combined_network_terms().is_some();
    let identity=if combined{
        let (id,plan,tag)=bridge.hd_network_scene_selection()?;
        let (_,station,_)=bridge.hd_combined_network_terms()?;
        if plan!=state.homebase_selection.as_slice()||tag!=state.tree_profile||station.is_empty(){return None;}
        id
    }else{bridge.station_solo_world()?};
    (state.station_vehicle&&state.world==identity&&bridge.extended_world_identity()==Some(identity)&&(bridge.role()==SessionRole::Solo||combined)
        &&bridge.fault().is_none()&&state.plan.matches(&view.terrain,&view.layout)
        &&state.plan.frozen_selection_bytes()==state.homebase_selection
        &&world.get_resource::<VerifiedOwnerTreeBank>().and_then(VerifiedOwnerTreeBank::profile_tag)==Some(state.tree_profile)
        &&world.get_resource::<ExtendedSessionOwner>().is_none_or(|o|binding_current_with_owner(world,state,bridge,o)))
        .then_some(&state.plan)
}
pub(super) fn clear(world:&mut World,view:&mut WorldView)->Result<(),String>{
    let reset=world.get_resource::<Pilot>().map(|p|p.frame).map_or(Ok(()),|frame|native_doors::sync_owner(world,view,None,frame));
    if let Some(state)=world.remove_resource::<NativeNormalHomebase>(){
        let cleared=view.support.clear_normal_homebase(&state.plan);
        if let Some(root)=state.root{let _=world.despawn(root);}
        cleared?;
    }reset
}

#[cfg(test)]
mod owned_rebase_tests {
    use super::*;
    use bevy::transform::TransformPlugin;
    fn graph(app:&mut App)->(Entity,Entity,Entity){
        let w=app.world_mut();
        let root=w.spawn(Transform::from_xyz(11.,-2.,4.)).id();
        let child=w.spawn((Transform::from_xyz(3.,1.,-5.).with_rotation(Quat::from_rotation_x(0.61)),ChildOf(root))).id();
        let leaf=w.spawn((Transform::from_xyz(-2.,4.,0.3).with_scale(Vec3::new(0.7,1.3,1.1)),ChildOf(child))).id();
        app.update();(root,child,leaf)
    }
    #[test]
    fn actual_owned_rebase_matches_bevy_ordinary_propagation_same_frame(){
        let mut immediate=App::new();immediate.add_plugins(TransformPlugin);let (r,c,l)=graph(&mut immediate);
        let mut ordinary=App::new();ordinary.add_plugins(TransformPlugin);let (rr,cc,ll)=graph(&mut ordinary);
        let next=Transform::from_xyz(2.3,-4.7,1.6).with_rotation(Quat::from_rotation_y(0.7)).with_scale(Vec3::new(1.1,0.9,1.2));
        immediate.world_mut().get_mut::<Transform>(r).unwrap().set_if_neq(next);
        ordinary.world_mut().get_mut::<Transform>(rr).unwrap().set_if_neq(next);
        let pending=*immediate.world().get::<GlobalTransform>(l).unwrap();
        let rows=plan_owned_scene_rebase(immediate.world(),r,BTreeSet::from([c,l]),&[]).unwrap();
        assert_eq!(*immediate.world().get::<GlobalTransform>(l).unwrap(),pending,"preflight must not write");
        publish_owned_scene_rebase(immediate.world_mut(),rows);ordinary.update();
        assert_ne!(*immediate.world().get::<GlobalTransform>(l).unwrap(),pending);
        for (a,b) in [(r,rr),(c,cc),(l,ll)]{assert_eq!(immediate.world().get::<GlobalTransform>(a),ordinary.world().get::<GlobalTransform>(b));}
    }
    #[test]
    fn owned_rebase_rejects_foreign_or_missing_without_any_global_write(){
        let mut app=App::new();app.add_plugins(TransformPlugin);let (r,c,l)=graph(&mut app);
        let old=*app.world().get::<GlobalTransform>(r).unwrap();
        app.world_mut().get_mut::<Transform>(r).unwrap().translation.x+=7.;
        let foreign=app.world_mut().spawn((Transform::IDENTITY,ChildOf(r))).id();
        assert!(plan_owned_scene_rebase(app.world(),r,BTreeSet::from([c,l]),&[]).is_err());
        assert!(plan_owned_scene_rebase(app.world(),r,BTreeSet::from([c,l]),&[foreign]).is_err()); // no sealed mesh
        app.world_mut().despawn(foreign);
        let disconnected=app.world_mut().spawn(Transform::IDENTITY).id();
        assert!(plan_owned_scene_rebase(app.world(),r,BTreeSet::from([c,l,disconnected]),&[]).is_err());
        app.world_mut().get_mut::<Transform>(l).unwrap().translation.x=f32::NAN;
        assert!(plan_owned_scene_rebase(app.world(),r,BTreeSet::from([c,l]),&[]).is_err());
        assert_eq!(*app.world().get::<GlobalTransform>(r).unwrap(),old);
    }
}
