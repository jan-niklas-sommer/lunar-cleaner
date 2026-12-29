//! E264 local physical cockpit weather read. One originally admitted HD
//! Fleet rig and its actual camera; no new collider, vehicle or weather owner.
//! Six bounded rays into loaded original cabin art establish PARTIAL cover.
use super::*;
use bevy::{asset::AssetId,ecs::system::SystemParam,gltf::{GltfMaterialName,GltfMeshName},math::Affine3A,
    mesh::{Indices,PrimitiveTopology,VertexAttributeValues},picking::mesh_picking::ray_cast::{Backfaces,ray_mesh_intersection}};

const MAX_NODES:usize=128;
const MAX_TRIANGLES:usize=200_000;
const PROBE_PERIOD_S:f64=0.25;
#[derive(Clone,Copy)]
struct Term{primitive:usize,material:usize,name:&'static str,glass:bool}
const fn solid(primitive:usize,material:usize,name:&'static str)->Term{Term{primitive,material,name,glass:false}}
const fn glass(primitive:usize,material:usize)->Term{Term{primitive,material,name:"Glass",glass:true}}
// Exact pinned LOD0 original scene headers. Paint is OPTIONAL only while
// its actual original StandardMaterial remains installed. Never treat a
// dry-wear variant, Seat, wheel, weapon, SeaGlass or decoration as cabin art.
const G:[Term;5]=[solid(0,3,"Dark"),solid(3,0,"Paint"),solid(4,2,"Trim"),solid(5,1,"Cream"),glass(9,16)];
const PLANE:[Term;5]=[solid(0,1,"Cream"),solid(2,0,"Paint"),solid(3,12,"Cabin"),solid(4,2,"Trim"),glass(5,16)];
const TRUCK:[Term;5]=[solid(0,3,"Dark"),solid(2,2,"Trim"),solid(4,0,"Paint"),solid(6,1,"Cream"),glass(10,17)];
const HOVER:[Term;5]=[solid(1,2,"Trim"),solid(2,1,"Cream"),solid(4,0,"Paint"),solid(7,11,"Cabin"),glass(8,17)];
const UFO:[Term;4]=[solid(4,7,"Brass"),solid(5,5,"Trim"),solid(8,2,"Cream"),glass(12,15)];
struct Spec{assembly:&'static str,mesh_name:&'static str,mesh:usize,camera:Vec3,seat:Vec3,glass_alpha:f32,
    terms:&'static [Term],range:[f32;5]}
fn spec(tier:usize)->Option<Spec>{Some(match tier{
    0=>Spec{assembly:"Joint_Chassis",mesh_name:"Surface_Joint_Chassis",mesh:4,camera:Vec3::new(-0.34,2.04,-0.41),seat:Vec3::new(-0.34,1.26,-0.25),glass_alpha:0.28,terms:&G,range:[0.70,0.95,1.60,0.95,2.80]},
    1=>Spec{assembly:"Ground",mesh_name:"Ground",mesh:0,camera:Vec3::new(-0.32,2.30,-0.80),seat:Vec3::new(-0.32,1.55,-0.65),glass_alpha:0.28,terms:&PLANE,range:[0.60,0.70,1.20,1.10,1.95]},
    2=>Spec{assembly:"Joint_Chassis",mesh_name:"Surface_Joint_Chassis",mesh:4,camera:Vec3::new(-0.52,2.63,-1.66),seat:Vec3::new(-0.52,1.85,-1.50),glass_alpha:0.28,terms:&TRUCK,range:[0.70,0.82,1.80,0.90,1.40]},
    3=>Spec{assembly:"Ground",mesh_name:"Ground",mesh:0,camera:Vec3::new(-0.60,2.20,-1.96),seat:Vec3::new(-0.60,1.46,-1.80),glass_alpha:0.28,terms:&HOVER,range:[0.80,0.90,1.95,1.30,1.75]},
    4=>Spec{assembly:"Ground",mesh_name:"Ground",mesh:0,camera:Vec3::new(-0.56,2.86,-0.16),seat:Vec3::new(-0.56,2.08,0.),glass_alpha:0.29,terms:&UFO,range:[1.05,1.90,2.85,2.30,2.55]},
    _=>return None,
})}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct CabinOwner{world:replica::WorldIdentity,tier:usize,root:Entity,scene:AssetId<WorldAsset>,camera:Entity}
#[derive(Clone,Copy)]
struct CabinBase{owner:CabinOwner,root_pose:Transform,root_global:GlobalTransform,camera_pose:Transform,camera_global:GlobalTransform}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct CabinAnchors{assembly:Entity,seat:Entity,eye:Entity}
#[derive(Clone,Copy)]
struct Primitive{entity:Entity,mesh:AssetId<Mesh>,material:AssetId<StandardMaterial>,term:Term,pose:Affine3A}
#[derive(Clone,Copy)]
struct Crossing{primitive:Primitive,index:usize,vertices:[Vec3;3],distance:f32}
#[derive(Clone)]
struct CabinProof{owner:CabinOwner,anchors:CabinAnchors,hits:[Option<Crossing>;6],coverage:f32}
#[derive(Resource,Default)]
struct NativeFleetCabin{proof:Option<CabinProof>,next_probe_s:f64}

/// The same existing native fleet owner installs this once. Source caches do
/// not exist on the legacy Fleet-only example or a remote Guest presentation.
pub(super) fn install(app:&mut App){
    app.init_resource::<NativeFleetCabin>().add_systems(PostUpdate,prepare
        .after(NativeFleetWoodReady).after(native_book::NativeBookVisibilityReady)
        .after(bevy::transform::TransformSystems::Propagate)
        .after(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
        .before(bevy::camera::visibility::VisibilitySystems::CheckVisibility));
}
/// Native weather can embed this read in its existing SystemParam, preserving
/// the one current weather presenter and existing system parameter count.
#[derive(SystemParam)]
struct FleetCabinOwnerRead<'w>{
    state:Option<Res<'w,NativeFleetCabin>>,gate:Option<Res<'w,NativeFleetFrame>>,models:Option<Res<'w,NativeFleetOriginals>>,
    bank:Option<Res<'w,VerifiedHdFleetModelBank>>,owner:Option<Res<'w,ExtendedSessionOwner>>,
    stream:Option<Res<'w,GlobalStreamRender>>,decor:Option<Res<'w,GlobalDecorBridge>>,
    trees:Option<Res<'w,VerifiedOwnerTreeBank>>,collision:Option<Res<'w,NativeOwnerTreeCollision>>,
}
#[derive(SystemParam)]
pub(crate) struct FleetCabinRead<'w,'s>{
    live:FleetCabinOwnerRead<'w>,
    roots:Query<'w,'s,(Entity,&'static WorldAssetRoot,&'static WorldInstance,&'static Transform,&'static GlobalTransform,
        &'static Visibility,&'static InheritedVisibility,Has<ChildOf>,Has<SolidSceneRoot>),With<fleet::Rig>>,
    cameras:Query<'w,'s,(Entity,&'static Camera,&'static Projection,&'static Transform,&'static GlobalTransform,Has<ChildOf>),With<GlobalCamera>>,
    nodes:Query<'w,'s,(Option<&'static Name>,Option<&'static Transform>,Option<&'static ChildOf>,Option<&'static Children>,
        Option<&'static Visibility>,Option<&'static InheritedVisibility>)>,
    node_globals:Query<'w,'s,&'static GlobalTransform>,
    primitives:Query<'w,'s,(&'static Mesh3d,&'static MeshMaterial3d<StandardMaterial>,&'static GltfMeshName,&'static GltfMaterialName,&'static GlobalTransform)>,
    meshes:Res<'w,Assets<Mesh>>,materials:Res<'w,Assets<StandardMaterial>>,assets:Res<'w,AssetServer>,instances:Res<'w,WorldInstanceSpawner>,time:Res<'w,Time>,
}
impl FleetCabinRead<'_, '_>{
    /// A time-varying scene/root/driver pose is always checked, but the cached
    /// surface witness is cabin-assembly-local and survives ordinary motion
    /// and origin rebases without a fresh geometry raycast. New scene/rig or a
    /// changed real source cannot reuse it. Only normal station HD Solo.
    fn current_base(&self,play:&NativeSessionPlay,fleet:&Fleet,pilot:&Pilot,view:&WorldView,post:bool)->Option<CabinBase>{
        let gate=self.live.gate.as_deref()?;let owner=self.live.owner.as_deref()?;let bank=self.live.bank.as_deref()?;let models=self.live.models.as_deref()?;
        let stream=self.live.stream.as_deref()?;let world=play.bridge.extended_world_identity()?;let (tier,dir,_,_)=fleet.wood_pose_key()?;
        let path=VerifiedHdFleetModelBank::model_path(tier,0)?;
        if play.bridge.role()!=SessionRole::Solo||!fleet.cabined_cockpit_selected()||!gate.is_active(play)||!gate.owns_seat(play,fleet)
            ||fleet.hd_wood_world()!=Some(world)||owner.world_identity()!=world||owner.station_selection().is_none()||owner.station_activation_pending()
            ||owner.fault().is_some()||owner.station_fleet_model_tag()!=bank.profile_tag()||owner.station_fleet_model_terms()!=bank.frozen_bytes()
            ||owner.normal_tree_profile_tag()!=play.normal_tree_tag||play.normal_tree_tag.is_none()
            ||self.live.trees.as_deref()?.profile_tag()!=play.normal_tree_tag||!models.tier_ready(bank,tier)
            ||!stream.observers_ready()||stream.stats().last_error.is_some()||stream.frame()!=pilot.frame
            ||pilot.dir.distance_squared(dir)>1e-20||view.center.is_none_or(|d|d.distance_squared(dir)>1e-20)
            ||!play.snow_ready||!play.history_ready{return None;}
        if post&&!gate.stationary_seat_current(play,fleet,pilot,stream,self.live.decor.as_deref(),self.live.trees.as_deref(),
            self.live.collision.as_deref(),Some(bank),Some(models)){return None;}
        let (root,asset,instance,pose,global,vis,inherited,parent,solid)=self.roots.single().ok()?;
        if gate.current_seat_rig()!=Some(root)||parent||!solid||*vis==Visibility::Hidden||!inherited.get()
            ||!models.matches_seated_lod0(tier,asset)||!self.instances.instance_is_ready(**instance)
            ||!self.assets.is_loaded_with_dependencies(asset.0.id())||!self.exact_asset(asset.0.id(),path,"Scene0"){return None;}
        let expected=fleet.native_model_pose(view,pilot.frame,play.bridge.surface()?,self.time.elapsed_secs())?;
        if !same_rig_transform(pose,&expected)||post&&!same_rig_transform(&global.compute_transform(),&expected){return None;}
        let (camera,actual,lens,camera_pose,camera_global,parent)=self.cameras.single().ok()?;
        if parent||!actual.is_active||!matches!(lens,Projection::Perspective(_))
            ||post&&!same_rig_transform(camera_pose,&camera_global.compute_transform()){return None;}
        Some(CabinBase{owner:CabinOwner{world,tier,root,scene:asset.0.id(),camera},root_pose:*pose,root_global:*global,
            camera_pose:*camera_pose,camera_global:*camera_global})
    }
    fn exact_asset<A:bevy::asset::Asset>(&self,id:AssetId<A>,path:&str,label:&str)->bool{
        self.assets.get_path(id).is_some_and(|p|p.source().as_str().is_none()&&p.path()==Path::new(path)&&p.label()==Some(label))
    }
    fn visible(&self,e:Entity)->bool{
        self.nodes.get(e).is_ok_and(|(_,_,_,_,vis,inherited)|vis!=Some(&Visibility::Hidden)&&inherited.is_some_and(|v|v.get()))
    }
    fn relative(&self,mut entity:Entity,root:Entity)->Option<Transform>{
        let mut pose=Transform::IDENTITY;
        for _ in 0..64{
            if entity==root{return Some(pose);}
            let(_,local,parent,_,_,_)=self.nodes.get(entity).ok()?;
            if !self.visible(entity){return None;}
            let joint=local?;pose=joint.mul_transform(pose);entity=parent?.parent();
        }None
    }
    fn find_anchors(&self,root:Entity)->Option<CabinAnchors>{
        let mut stack=vec![root];let mut count=0usize;let mut eye=None;let mut seat=None;
        while let Some(e)=stack.pop(){
            count+=1;if count>MAX_NODES||stack.len()>MAX_NODES{return None;}
            let(name,_,_,children,_,_)=self.nodes.get(e).ok()?;
            match name.map(|n|n.as_str()){
                Some("Camera")=>{if eye.replace(e).is_some(){return None;}}
                Some("Seat_Driver")=>{if seat.replace(e).is_some(){return None;}}
                _=>{}
            }
            if let Some(children)=children{if count+stack.len()+children.len()>MAX_NODES{return None;}stack.extend(children.iter());}
        }
        let eye=eye?;let seat=seat?;let assembly=self.nodes.get(eye).ok()?.2?.parent();
        if self.nodes.get(seat).ok()?.2?.parent()!=assembly{return None;}
        Some(CabinAnchors{assembly,seat,eye})
    }
    fn actual_anchor(&self,base:CabinBase,anchors:CabinAnchors,fleet:&Fleet,spec:&Spec,post:bool)->Option<Affine3A>{
        let (name,_,_,_,_,_)=self.nodes.get(anchors.assembly).ok()?;
        if name?.as_str()!=spec.assembly||!self.visible(anchors.assembly){return None;}
        let parent_pose=self.relative(anchors.assembly,base.owner.root)?;
        for (entity,name,local) in [(anchors.eye,"Camera",spec.camera),(anchors.seat,"Seat_Driver",spec.seat)]{
            let(n,pose,parent,_,_,_)=self.nodes.get(entity).ok()?;
            if n?.as_str()!=name||parent?.parent()!=anchors.assembly||!self.visible(entity)
                ||!same_rig_transform(pose?,&Transform::from_translation(local)){return None;}
        }
        let eye_local=self.relative(anchors.eye,base.owner.root)?;
        let expected=fleet.cabin_camera_pose(base.root_pose.mul_transform(eye_local))?;
        if !same_rig_transform(&base.camera_pose,&expected)||post&&!same_rig_transform(&base.camera_global.compute_transform(),&expected){return None;}
        let affine=base.root_global.affine()*parent_pose.compute_affine();
        if post{
            if !native_homebase::propagated_affine_matches(self.node_globals.get(anchors.assembly).ok()?.affine(),affine){return None;}
            for (entity,local) in [(anchors.eye,spec.camera),(anchors.seat,spec.seat)]{
                let expected=affine*Transform::from_translation(local).compute_affine();
                if !native_homebase::propagated_affine_matches(self.node_globals.get(entity).ok()?.affine(),expected){return None;}
            }
        }
        affine.is_finite().then_some(affine)
    }
    fn actual_primitive(&self,c:CabinOwner,anchors:CabinAnchors,spec:&Spec,term:Term,e:Entity,
        assembly_global:Affine3A,post:bool)->Option<Primitive>{
        let(_,pose,parent,_,_,_)=self.nodes.get(e).ok()?;
        if parent?.parent()!=anchors.assembly||!self.visible(e)||!same_rig_transform(pose?,&Transform::IDENTITY){return None;}
        let (mesh,material,mesh_name,material_name,global)=self.primitives.get(e).ok()?;
        if mesh_name.0.as_str()!=spec.mesh_name||material_name.0.as_str()!=term.name{return None;}
        let path=VerifiedHdFleetModelBank::model_path(c.tier,0)?;
        if !self.exact_asset(mesh.0.id(),path,&format!("Mesh{}/Primitive{}",spec.mesh,term.primitive))
            ||!self.exact_asset(material.0.id(),path,&format!("Material{}/std",term.material)){return None;}
        let mat=self.materials.get(material.0.id())?;let alpha=mat.base_color.to_linear().alpha;
        let wrong_material=if term.glass{mat.alpha_mode!=AlphaMode::Blend||(alpha-spec.glass_alpha).abs()>0.002}
            else{mat.alpha_mode!=AlphaMode::Opaque||(alpha-1.).abs()>0.002};
        if !alpha.is_finite()||mat.specular_transmission!=0.||mat.unlit||wrong_material{return None;}
        if self.meshes.get(mesh.0.id())?.primitive_topology()!=PrimitiveTopology::TriangleList{return None;}
        let local=pose?.compute_affine();
        if post&&!native_homebase::propagated_affine_matches(global.affine(),assembly_global*local){return None;}
        Some(Primitive{entity:e,mesh:mesh.0.id(),material:material.0.id(),term,pose:local})
    }
    fn geometry_current(&self,base:CabinBase,proof:&CabinProof,fleet:&Fleet,post:bool)->bool{
        let Some(spec)=spec(base.owner.tier)else{return false;};
        if base.owner!=proof.owner{return false;}
        let Some(assembly)=self.actual_anchor(base,proof.anchors,fleet,&spec,post)else{return false;};
        proof.hits.iter().flatten().all(|hit|{
            let prior=hit.primitive;
            self.actual_primitive(base.owner,proof.anchors,&spec,prior.term,prior.entity,assembly,post)
                .filter(|p|p.mesh==prior.mesh&&p.material==prior.material&&native_homebase::propagated_affine_matches(p.pose,prior.pose))
                .and_then(|p|triangle(self.meshes.get(p.mesh)?,hit.index,p.pose))
                .is_some_and(|vertices|vertices.into_iter().zip(hit.vertices).all(|(a,b)|a.distance_squared(b)<=0.002_f32.powi(2)))
        })
    }
    fn probe(&self,base:CabinBase,fleet:&Fleet)->Option<CabinProof>{
        let spec=spec(base.owner.tier)?;let anchors=self.find_anchors(base.owner.root)?;
        let assembly=self.actual_anchor(base,anchors,fleet,&spec,true)?;
        let children=self.nodes.get(anchors.assembly).ok()?.3?;
        let mut surfaces=Vec::new();let mut triangles=0usize;
        for &term in spec.terms{
            let mut candidates=children.iter().filter_map(|e|self.actual_primitive(base.owner,anchors,&spec,term,e,assembly,true));
            let Some(p)=candidates.next()else{continue;};if candidates.next().is_some(){return None;}
            let mesh=self.meshes.get(p.mesh)?;
            let VertexAttributeValues::Float32x3(vertices)=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?else{return None;};
            let count=mesh.try_indices_option().ok()?.map_or(vertices.len(),|i|i.len());
            if count==0||count%3!=0{return None;}
            triangles=triangles.checked_add(count/3)?;surfaces.push(p);
        }
        // Two separate narrow roof samples near the actual eye plus four
        // lateral cardinal directions. No single thin decor hit or one glass
        // window alone can earn cover; no sampled ray set proves a sealed room.
        if surfaces.is_empty()||triangles.checked_mul(6)?>MAX_TRIANGLES{return None;}
        let directions=[(spec.camera-Vec3::X*0.08,Vec3::Y,spec.range[0]),(spec.camera+Vec3::X*0.08,Vec3::Y,spec.range[0]),
            (spec.camera,-Vec3::X,spec.range[1]),(spec.camera,Vec3::X,spec.range[2]),
            (spec.camera,-Vec3::Z,spec.range[3]),(spec.camera,Vec3::Z,spec.range[4])];
        let hits=directions.map(|(origin,dir,reach)|{
            surfaces.iter().filter_map(|p|crossing(self.meshes.get(p.mesh)?,*p,origin,dir,reach))
                .min_by(|a,b|a.distance.total_cmp(&b.distance))
        });
        let lateral=hits[2..].iter().flatten().count();
        if hits[0].is_none()||hits[1].is_none()||lateral<2||!hits[2..].iter().flatten().any(|h|h.primitive.term.glass){return None;}
        Some(CabinProof{owner:base.owner,anchors,hits,coverage:(0.65+0.10*(lateral-2) as f32).min(0.85)})
    }
    /// Fail-closed current read only after the actual DriverView Update set.
    /// Existing weather's current actor/view still owns the outside weather;
    /// an unsupported/missing/third-person seat never becomes an assumed roof.
    pub(crate) fn coverage(&self,play:&NativeSessionPlay,fleet:&Fleet,pilot:&Pilot,view:&WorldView,camera:&Transform)->Option<f32>{
        let proof=self.live.state.as_deref()?.proof.as_ref()?;let base=self.current_base(play,fleet,pilot,view,false)?;
        (same_rig_transform(camera,&base.camera_pose)&&self.geometry_current(base,proof,fleet,false)).then_some(proof.coverage)
    }
}
fn triangle(mesh:&Mesh,index:usize,pose:Affine3A)->Option<[Vec3;3]>{
    let VertexAttributeValues::Float32x3(p)=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?else{return None;};
    let i=index.checked_mul(3)?;let ids=mesh.try_indices_option().ok()?;
    let get=|j:usize|->Option<Vec3>{
        let id=match ids{Some(Indices::U16(v))=>usize::from(*v.get(j)?),Some(Indices::U32(v))=>*v.get(j)? as usize,None=>j};
        let v=pose.transform_point3(Vec3::from_array(*p.get(id)?));v.is_finite().then_some(v)
    };
    Some([get(i)?,get(i.checked_add(1)?)?,get(i.checked_add(2)?)?])
}
fn crossing(mesh:&Mesh,p:Primitive,origin:Vec3,direction:Vec3,reach:f32)->Option<Crossing>{
    let VertexAttributeValues::Float32x3(vertices)=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()?else{return None;};
    if vertices.iter().any(|v|!Vec3::from_array(*v).is_finite()){return None;}
    let ray=Ray3d::new(origin,Dir3::new(direction).ok()?);
    let hit=match mesh.try_indices_option().ok()?{
        Some(Indices::U16(i))=>{if i.iter().any(|&v|usize::from(v)>=vertices.len()){return None;}
            ray_mesh_intersection(ray,&p.pose,vertices,None,Some(i),None,Backfaces::Include)}
        Some(Indices::U32(i))=>{if i.iter().any(|&v|v as usize>=vertices.len()){return None;}
            ray_mesh_intersection(ray,&p.pose,vertices,None,Some(i),None,Backfaces::Include)}
        None=>ray_mesh_intersection::<u32>(ray,&p.pose,vertices,None,None,None,Backfaces::Include),
    }?;
    let distance=(hit.point-origin).dot(direction);let index=hit.triangle_index?;let actual=hit.triangle?;
    let verts=triangle(mesh,index,p.pose)?;let normal=(verts[1]-verts[0]).cross(verts[2]-verts[0]).try_normalize()?;
    if !distance.is_finite()||distance<=0.035||distance>reach||(hit.point-(origin+direction*distance)).length_squared()>1e-6
        ||normal.dot(direction).abs()<0.20||!actual.into_iter().zip(verts).all(|(a,b)|a.distance_squared(b)<=0.002_f32.powi(2)){return None;}
    Some(Crossing{primitive:p,index,vertices:verts,distance})
}
fn prepare(world:&mut World,read:&mut SystemState<FleetCabinRead>){
    let active=world.get_resource::<native_visuals::NativeVisualSession>().is_some_and(|s|s.selected_weather_audio())
        &&world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|s.is_hidden())
        &&world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|!m.blocks_input());
    if !active{world.resource_mut::<NativeFleetCabin>().proof=None;return;}
    let now=world.resource::<Time>().elapsed_secs_f64();
    let (proof,attempt)=(||->Option<(Option<CabinProof>,bool)>{
            let play=world.get_resource::<NativeSessionPlay>()?;let fleet=world.get_resource::<Fleet>()?;
            let pilot=world.get_resource::<Pilot>()?;let view=world.get_resource::<WorldView>()?;
            let current=read.get(world).ok()?;let base=current.current_base(play,fleet,pilot,view,true)?;
            let cache=current.live.state.as_deref()?;
            if let Some(proof)=cache.proof.as_ref().filter(|p|current.geometry_current(base,p,fleet,true)){
                return Some((Some(proof.clone()),false));
            }
            if !now.is_finite()||now<cache.next_probe_s{return Some((None,false));}
            Some((current.probe(base,fleet),true))
    })().unwrap_or((None,false));
    let mut state=world.resource_mut::<NativeFleetCabin>();state.proof=proof;
    if attempt{state.next_probe_s=now+PROBE_PERIOD_S;}
}
