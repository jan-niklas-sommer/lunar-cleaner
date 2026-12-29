//! Explicit selected normal Forest Homebase source staging. No sandbox
//! controller, wallet, second FrostSurface or synthetic scene is involved.
//! Central entry must bind the frozen placement bytes in a NEW authority
//! profile and install exactly one owner; old V1-V4/Complete are untouched.
use super::*;
use bevy::{math::Affine3A,mesh::VertexAttributeValues,
    world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use preview_world_support::{NormalHomebasePlan,HOMEBASE_MODEL_PATH,NORMAL_HOMEBASE_MODEL_BYTES,
    NORMAL_HOMEBASE_MODEL_FNV64};
use replica::WorldIdentity;
use global_extended_owner::ExtendedSessionOwner;
use global_vegetation_icicles::owner_tree_bank::VerifiedOwnerTreeBank;
use std::io::Read as _;
const MAX_VERTICES:usize=500_000;
const MAX_DESCENDANTS:usize=4096;

/// Pin the actual original staged bytes, not a similarly named placeholder
/// scene or geometry of another LOD. Existing independent asset packaging
/// also verifies the Git blob and all original texture dependencies.
fn verify_original(asset_root:&Path)->Result<(),String>{
    let path=asset_root.join(HOMEBASE_MODEL_PATH);
    let mut input=std::fs::File::open(&path).map_err(|e|format!("{}: {e}",path.display()))?;
    if input.metadata().map_err(|e|e.to_string())?.len()!=NORMAL_HOMEBASE_MODEL_BYTES{
        return Err("normal Homebase original file size differs".into());
    }
    let mut hash=0xcbf29ce484222325_u64;let mut total=0_u64;let mut buffer=[0;64*1024];
    loop{let n=input.read(&mut buffer).map_err(|e|e.to_string())?;if n==0{break;}
        total=total.checked_add(n as u64).ok_or("Homebase byte count overflow")?;
        if total>NORMAL_HOMEBASE_MODEL_BYTES{return Err("normal Homebase file content changed".into());}
        for &b in &buffer[..n]{hash=(hash^u64::from(b)).wrapping_mul(0x100000001b3);}
    }
    if total!=NORMAL_HOMEBASE_MODEL_BYTES||hash!=NORMAL_HOMEBASE_MODEL_FNV64{return Err("normal Homebase original byte identity differs".into());}
    Ok(())
}
/// Detached preparation: actual plan, original staged file and actual Bevy
/// scene handle only. No entities/support are made before outer validation.
pub(super) struct PreparedNormalHomebase{plan:NormalHomebasePlan,scene:Handle<WorldAsset>}
impl PreparedNormalHomebase{
    pub(super) fn prepare(asset_root:&Path,server:&AssetServer,plan:NormalHomebasePlan)->Result<Self,String>{
        verify_original(asset_root)?;
        let scene=server.load(GltfAssetLabel::Scene(0).from_asset(HOMEBASE_MODEL_PATH));
        Ok(Self{plan,scene})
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
struct NativeNormalHomebase{
    world:WorldIdentity,plan:NormalHomebasePlan,homebase_selection:Vec<u8>,tree_profile:u64,scene:Handle<WorldAsset>,root:Option<Entity>,
    revealed:bool,ready:bool,visible_confirmed:bool,visible_meshes:Vec<Entity>,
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
fn source_shape(scene:&WorldAsset,meshes:&Assets<Mesh>)->Result<(),String>{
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
    let mut low=Vec3::splat(f32::INFINITY);let mut high=Vec3::splat(f32::NEG_INFINITY);let mut vertices=0usize;let mut pot_mesh=false;
    for (entity,mesh) in q.iter(w){
        let m=local_pose(w,entity).ok_or("invalid original Homebase mesh ancestry")?;
        let data=meshes.get(&mesh.0).ok_or("original Homebase mesh not loaded")?;
        let Ok(VertexAttributeValues::Float32x3(p))=data.try_attribute(Mesh::ATTRIBUTE_POSITION)else{return Err("original Homebase has invalid mesh positions".into());};
        vertices=vertices.checked_add(p.len()).ok_or("original Homebase vertex count overflow")?;
        if vertices>MAX_VERTICES{return Err("original Homebase vertex bound exceeded".into());}
        pot_mesh|=under(w,entity,pot)&&!p.is_empty();
        for &v in p{let p=m.transform_point3(Vec3::from_array(v));if !p.is_finite(){return Err("invalid original Homebase vertex".into());}low=low.min(p);high=high.max(p);}
    }
    // Coarse safety envelope from actual source GLB metadata (the measured
    // ACCESSOR corner AABB may be conservatively bigger than real vertices).
    // Combined with exact file pin and anchor checks; never used as a collider.
    if !pot_mesh||vertices==0||!low.is_finite()||!high.is_finite()||low.x< -7.40||low.x> -6.80||high.x<6.80||high.x>7.30
        ||low.y< -0.36||low.y> -0.26||high.y<12.5||high.y>13.55||low.z< -17.15||low.z> -16.96||high.z<7.8||high.z>8.34{
        return Err("original Homebase geometry/collision envelope differs".into());
    }Ok(())
}
fn actual_pose(plan:&NormalHomebasePlan)->BodyPose{
    let f=plan.base().frame;BodyPose{origin:f.origin,x:f.right,y:f.up,z:f.back,scale:Vec3::ONE}
}
/// Register exact selected live world only. This function is not called by
/// current legacy or Complete startup paths. Host/guest withheld until new
/// profile negotiation and identical loaded support are implemented.
pub(super) fn install_selected(world:&mut World,selected:SelectedNormalHomebase)->Result<(),String>{
    if world.contains_resource::<CompleteHomebase>()||world.contains_resource::<NativeNormalHomebase>(){
        return Err("refuse duplicate original Homebase root".into());
    }
    let play=world.get_resource::<NativeSessionPlay>().ok_or("normal Homebase actual session missing")?;
    let view=world.get_resource::<WorldView>().ok_or("normal Homebase actual terrain missing")?;
    let actual=world.get_resource::<ExtendedSessionOwner>().ok_or("actual selected extended owner missing")?;
    let homebase_selection=selected.prepared.plan.frozen_selection_bytes();
    let tree_profile=actual.normal_tree_profile_tag().ok_or("normal selected HD capability absent")?;
    if play.bridge.role()!=SessionRole::Solo||play.bridge.extended_world_identity()!=Some(selected.world)
        ||actual.world_identity()!=selected.world||actual.normal_homebase_selection()!=Some(homebase_selection.as_slice())
        ||world.get_resource::<VerifiedOwnerTreeBank>().and_then(VerifiedOwnerTreeBank::profile_tag)!=Some(tree_profile)
        ||play.bridge.fault().is_some()||!selected.prepared.plan.matches(&view.terrain,&view.layout){
        return Err("normal Homebase selected live authority/HD mismatch".into());
    }
    world.insert_resource(NativeNormalHomebase{world:selected.world,plan:selected.prepared.plan,homebase_selection,tree_profile,
        scene:selected.prepared.scene,root:None,revealed:false,ready:false,visible_confirmed:false,visible_meshes:Vec::new()});Ok(())
}
/// Check materialized original meshes before revealing. Ignore intentionally
/// hidden authored helper descendants, not the staging root's blanket hide.
fn contact_meshes(world:&World,root:Entity)->Result<Option<Vec<Entity>>,String>{
    let Some(children)=world.get::<Children>(root)else{return Ok(None);};
    let mut work:Vec<Entity>=children.iter().collect();let mut count=0usize;let mut meshes=Vec::new();
    while let Some(e)=work.pop(){count+=1;if count>MAX_DESCENDANTS{return Err("normal Homebase hierarchy bound exceeded".into());}
        if world.get::<Visibility>(e)==Some(&Visibility::Hidden){continue;}
        if world.get::<Mesh3d>(e).is_some(){
            if !matches!(world.get::<SceneContactTag>(e),Some(SceneContactTag::SolidBlocker|SceneContactTag::SnowSurface(_)|SceneContactTag::ShaderVertexAlpha(_))){return Ok(None);}
            meshes.push(e);
        }
        if let Some(children)=world.get::<Children>(e){work.extend(children.iter());}
    }Ok((!meshes.is_empty()).then_some(meshes))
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
fn relative_visible_pose(world:&World,mut e:Entity,root:Entity)->Option<Affine3A>{
    let mut a=Affine3A::IDENTITY;
    for _ in 0..64{
        if e==root{return a.is_finite().then_some(a);}
        if world.get::<Visibility>(e)==Some(&Visibility::Hidden){return None;}
        if let Some(t)=world.get::<Transform>(e){a=t.compute_affine()*a;}
        e=world.get::<ChildOf>(e)?.parent();
    }None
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
    if !base_root_current(world,s,root)||s.visible_meshes.is_empty(){return Err("actual normal Homebase original root/meshes lost".into());}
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
    for &e in &s.visible_meshes{
        if world.get::<Mesh3d>(e).is_none()||!matches!(world.get::<SceneContactTag>(e),Some(SceneContactTag::SolidBlocker|SceneContactTag::SnowSurface(_)|SceneContactTag::ShaderVertexAlpha(_))){
            return Err("normal Homebase visible mesh/contact tag lost".into());
        }
        let local=relative_visible_pose(world,e,root).ok_or("normal Homebase visible mesh hierarchy changed")?;
        if world.get::<InheritedVisibility>(e)!=Some(&InheritedVisibility::VISIBLE){
            if s.visible_confirmed{return Err("normal Homebase visible mesh disappeared".into());}pending=true;
        }
        pending|=!check_global(e,root_pose*local)?;
    }
    Ok(!pending)
}
fn binding_current_with_owner(world:&World,s:&NativeNormalHomebase,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner)->bool{
    bridge.role()==SessionRole::Solo&&bridge.extended_world_identity()==Some(s.world)&&bridge.fault().is_none()
        &&owner.world_identity()==s.world&&owner.fault().is_none()
        &&owner.normal_homebase_selection()==Some(s.homebase_selection.as_slice())&&owner.normal_tree_profile_tag()==Some(s.tree_profile)
        &&world.get_resource::<VerifiedOwnerTreeBank>().and_then(VerifiedOwnerTreeBank::profile_tag)==Some(s.tree_profile)
}
fn binding_current(world:&World,s:&NativeNormalHomebase,bridge:&GlobalSessionBridge)->bool{
    world.get_resource::<ExtendedSessionOwner>().is_some_and(|owner|binding_current_with_owner(world,s,bridge,owner))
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
                let original=world.resource::<Assets<WorldAsset>>().get(&state.scene).ok_or("loaded original Homebase scene missing")?;
                source_shape(original,world.resource::<Assets<Mesh>>())?;
                let root=world.spawn((Name::new("Tatsaechliche normale Homebase"),NormalHomebaseRoot,SolidSceneRoot,
                    pose.transform(frame),pose,WorldAssetRoot(state.scene.clone()),Visibility::Hidden)).id();
                state.root=Some(root);return Ok(NormalHomebaseStatus::Loading);
            }
            let root=state.root.ok_or("normal Homebase root missing")?;
            if !base_root_current(world,&state,root){return Err("normal Homebase root lost original identity/collision tag".into());}
            let ready=world.get::<WorldInstance>(root).is_some_and(|id|world.resource::<WorldInstanceSpawner>().instance_is_ready(**id));
            world.entity_mut(root).insert(pose.transform(frame));
            if !ready{if state.visible_confirmed{return Err("normal Homebase instance no longer ready".into());}return Ok(NormalHomebaseStatus::Loading);}
            if !state.revealed{
                let Some(meshes)=contact_meshes(world,root)?else{return Ok(NormalHomebaseStatus::Loading);};
                state.visible_meshes=meshes;
                world.entity_mut(root).insert(Visibility::Inherited);state.revealed=true;
                return Ok(NormalHomebaseStatus::Loading);
            }
            if !base_presentation_current(world,&state,root,frame)?{return Ok(NormalHomebaseStatus::Loading);}
            // Every support mirror gets the same actual selected original
            // base. The pure side-yard proof is NOT an installed wing.
            view.support.install_normal_homebase(&view.terrain,&view.layout,&state.plan)?;
            state.ready=true;state.visible_confirmed=true;Ok(NormalHomebaseStatus::Ready)
        })();
        if !matches!(&result,Ok(NormalHomebaseStatus::Ready)){
            let cleared=view.support.clear_normal_homebase(&state.plan);state.ready=false;
            if result.is_err()||cleared.is_err(){if let Some(root)=state.root.filter(|r|world.get_entity(*r).is_ok()){
                world.entity_mut(root).insert(Visibility::Hidden);
            }state.revealed=false;state.visible_meshes.clear();}
            cleared?;
        }
        result
    })
}
/// Read-only actual original base availability. A future paid wing quote
/// still requires actual imported/post/sweep/occupancy proof at this site.
pub(super) fn ready_plan<'a>(world:&'a World,bridge:&GlobalSessionBridge)->Option<&'a NormalHomebasePlan>{
    ready_plan_with_owner(world,bridge,world.get_resource::<ExtendedSessionOwner>()?)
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
pub(super) fn clear(world:&mut World,view:&mut WorldView)->Result<(),String>{
    if let Some(state)=world.remove_resource::<NativeNormalHomebase>(){
        let cleared=view.support.clear_normal_homebase(&state.plan);
        if let Some(root)=state.root{let _=world.despawn(root);}
        cleared?;
    }Ok(())
}
