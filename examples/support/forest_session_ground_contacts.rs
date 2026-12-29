//! E255 read-only current ground contact samples from the one native owner.
//! No input, raycast gameplay authority, wheel controller or snow state.
use super::*;
use bevy::{asset::AssetId,camera::{primitives::Aabb,visibility::RenderLayers},
    gltf::GltfMaterialName,mesh::{Indices,PrimitiveTopology,VertexAttributeValues}};
use streaming::{ChunkId,ChunkLod};
use terrain::WaterKind;
use std::collections::BTreeSet;

const MAX_RIG_NODES:usize=512;
const MAX_SOURCE_TRIANGLES:usize=8192;
const MAX_PATCH_TRIANGLES:usize=96;
const MAX_PATCH_CHUNKS:usize=4;
const MAX_PATCH_M:f64=0.55;

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) struct Key {generation:u64,world:replica::WorldIdentity,role:SessionRole,guest:Option<u64>}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(super) enum Mode {Foot,Vehicle{rig:Entity,tier:usize},Other}
#[derive(Clone,Copy)]
pub(super) struct Sample {
    pub lane:u8,pub body:DVec3,pub heading:DVec3,pub width:f32,pub snow:bool,
}
#[derive(Clone)]
pub(super) struct GroundRead {
    pub key:Key,pub frame:LocalFrame,pub confirmed_frame:u64,pub source:u64,
    pub now:f64,pub observer:DVec3,pub mode:Mode,pub foot:Option<transport::BodyPose>,
    pub contacts:Vec<Sample>,
}
/// The exact current visual snapshot, generated once and shared with living
/// nature. The consuming system must be ordered after NativeGroundContacts.
#[derive(Resource,Default)]
pub(super) struct GroundContactFrame(pub Option<GroundRead>);
#[derive(SystemSet,Debug,Clone,Copy,PartialEq,Eq,Hash)]
pub(super) struct NativeGroundContacts;

pub(super) fn key(world:&World,play:&NativeSessionPlay)->Option<Key>{
    let state=world.get_resource::<NativeVisualSession>()?;
    let role=play.bridge.role();let guest=play.bridge.guest_session();
    if !state.active||play.fatal_visual||play.bridge.fault().is_some()
        ||(role==SessionRole::Guest&&guest.is_none()){return None;}
    Some(Key{generation:state.generation,world:play.bridge.extended_world_identity()?,role,guest})
}
fn visible(world:&World,e:Entity)->bool{
    world.get::<Visibility>(e).is_some_and(|v|*v!=Visibility::Hidden)
        &&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())
        &&world.get::<RenderLayers>(e).is_none_or(|v|v.intersects(&RenderLayers::default()))
}
fn near_transform(a:Transform,b:Transform)->bool{
    a.translation.is_finite()&&a.rotation.is_finite()&&a.scale.is_finite()
        &&a.translation.distance_squared(b.translation)<=1e-6
        &&a.rotation.dot(b.rotation).abs()>=1.-1e-6
        &&(a.scale-b.scale).abs().max_element()<=1e-5
}
pub(super) fn body_transform(frame:LocalFrame,origin:DVec3)->Option<Transform>{
    let t=frame.body_to_local(origin).as_vec3();
    let r=Quat::from_mat3(&Mat3::from_cols(frame.vector_to_local(DVec3::X).as_vec3(),
        frame.vector_to_local(DVec3::Y).as_vec3(),frame.vector_to_local(DVec3::Z).as_vec3())).normalize();
    (t.is_finite()&&r.is_finite()).then_some(Transform::from_translation(t).with_rotation(r))
}
fn current_frost(world:&World,play:&NativeSessionPlay)->Option<()>{
    let snow=world.get_resource::<GlobeSnow>()?;
    let SnowFrostOwner::Native{frontier,extended}=snow.frost_owner? else{return None;};
    let actual=SessionWetnessFrontier::from_session(&play.bridge);
    (extended==play.bridge.extended_world_identity()&&frontier.role==actual.role
        &&frontier.world==actual.world&&frontier.binding==actual.binding
        &&frontier.sequence==actual.sequence&&frontier.area.map(f64::to_bits)==actual.area.map(f64::to_bits)).then_some(())
}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(super) struct SurfaceToken {
    pub id:ChunkId,entity:Entity,parent:Entity,mesh:AssetId<Mesh>,request:ChunkMeshRequest,snow:bool,
}
/// Exactly one current admitted Earth row and its corresponding existing
/// SnowResident (including explicit no-shell state). Check the actual
/// transform against the original immutable chunk anchor, not another mesh.
pub(super) fn surface_token(world:&World,id:ChunkId,snow_surface:bool)->Option<(SurfaceToken,DVec3)>{
    let play=world.get_resource::<NativeSessionPlay>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let snow=world.get_resource::<GlobeSnow>()?;
    let request=stream.active_request(id)?;
    if request.spec.lod!=ChunkLod::Near||play.pending.contains(&id){return None;}
    let (parent,_)=stream.active_entities(id)?;
    let mark=world.get::<GlobalStreamChunkPart>(parent)?;
    let row=snow.resident.get(&id)?;
    let origin=stream.terrain().ground_position(stream.state().grid().center(id)?)?;
    let expected=body_transform(stream.frame(),origin)?;
    if mark.staged||mark.layer!=StreamSurfaceLayer::Earth||mark.request!=request
        ||row.request!=request||row.parent!=parent||!visible(world,parent)
        ||world.get::<ChildOf>(parent).is_some()
        ||!near_transform(*world.get::<Transform>(parent)?,expected)
        ||!near_transform(world.get::<GlobalTransform>(parent)?.compute_transform(),expected)
    {return None;}
    let earth=world.get::<Mesh3d>(parent)?.0.id();
    let assets=world.get_resource::<Assets<Mesh>>()?;
    assets.get(earth)?;
    let (entity,mesh)=if snow_surface{
        let (e,h)=row.part.as_ref()?;
        if world.get::<ChildOf>(*e)?.parent()!=parent||world.get::<Transform>(*e)!=Some(&Transform::IDENTITY)
            ||!visible(world,*e)||!near_transform(world.get::<GlobalTransform>(*e)?.compute_transform(),expected)
            ||world.get::<Mesh3d>(*e)?.0.id()!=h.id(){return None;}
        assets.get(h)?;
        (*e,h.id())
    }else{(parent,earth)};
    Some((SurfaceToken{id,entity,parent,mesh,request,snow:snow_surface},origin))
}
pub(super) fn still_current(world:&World,token:SurfaceToken)->bool{
    surface_token(world,token.id,token.snow).is_some_and(|(new,_)|new==token)
}
/// Read actual terrain/Frost ground, not a radial reference sphere or water.
/// Occupied structures and nonterrain floors never receive these marks.
fn ground_sample(world:&World,point:DVec3)->Option<(terrain::TerrainSample,u8)>{
    let play=world.get_resource::<NativeSessionPlay>()?;
    let view=world.get_resource::<WorldView>()?;
    let dir=point.try_normalize()?;
    let sample=view.terrain.sample(dir)?;
    let depth=play.bridge.surface()?.frost_at(dir)?;
    if sample.water!=WaterKind::Dry||!sample.normal.is_finite()||sample.normal.dot(dir)<0.6

    {return None;}
    Some((sample,depth))
}
fn support_contact(world:&World,point:DVec3,bare_foot:bool)->Option<(DVec3,bool)>{
    let (sample,depth)=ground_sample(world,point)?;
    if world.get_resource::<WorldView>()?.support.blocked(sample.ground_position()){return None;}
    let skin=SNOW_M*f64::from(depth)/255.;
    let expected=sample.ground_radius_m+if bare_foot{0.}else{skin};
    let tolerance=if bare_foot{0.035}else{0.060};
    if (point.length()-expected).abs()>tolerance{return None;}
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let snow=depth!=0;
    let id=stream.state().grid().cell_for(sample.direction)?;
    surface_token(world,id,snow)?;
    Some((sample.direction*(sample.ground_radius_m+skin),snow))
}

fn rig_descendants(world:&World,root:Entity)->Option<Vec<Entity>>{
    let mut seen=BTreeSet::new();let mut stack=vec![root];let mut out=Vec::new();
    while let Some(e)=stack.pop(){
        if !seen.insert(e)||seen.len()>MAX_RIG_NODES||world.get_entity(e).is_err(){return None;}
        out.push(e);
        if let Some(children)=world.get::<Children>(e){stack.extend(children.iter());}
    }
    Some(out)
}
fn named_wheel(world:&World,nodes:&[Entity],name:&str)->Option<Entity>{
    let mut matches=nodes.iter().copied().filter(|e|world.get::<Name>(*e).is_some_and(|n|n.as_str()==name));
    let result=matches.next()?;
    matches.next().is_none().then_some(result)
}
fn rubber_wheel(world:&World,wheel:Entity,frame:LocalFrame,root_path:&str,lane:u8)->Option<Sample>{
    // Original wheel joints and their visible Rubber primitive, not body
    // envelope or front-heater width. Their actual pose includes steering.
    let nodes=rig_descendants(world,wheel)?;
    let mut rubber=nodes.into_iter().filter(|e|world.get::<GltfMaterialName>(*e).is_some_and(|m|m.0=="Rubber"));
    let e=rubber.next()?;
    if rubber.next().is_some()||!visible(world,e){return None;}
    let mesh=&world.get::<Mesh3d>(e)?.0;
    let material=&world.get::<MeshMaterial3d<StandardMaterial>>(e)?.0;
    let server=world.get_resource::<AssetServer>()?;
    if server.get_path(mesh.id())?.path()!=std::path::Path::new(root_path)
        ||server.get_path(material.id())?.path()!=std::path::Path::new(root_path)
        ||world.get_resource::<Assets<Mesh>>()?.get(mesh).is_none()
        ||world.get_resource::<Assets<StandardMaterial>>()?.get(material).is_none(){return None;}
    let bounds=world.get::<Aabb>(e)?;
    let global=world.get::<GlobalTransform>(e)?;
    let (scale,rotation,_)=global.to_scale_rotation_translation();
    let width=2.*bounds.half_extents.x*scale.x.abs();
    let radius=bounds.half_extents.y.max(bounds.half_extents.z)*scale.y.abs();
    if !bounds.center.is_finite()||!bounds.half_extents.is_finite()||!global.affine().is_finite()
        ||!scale.is_finite()||!rotation.is_finite()||(scale.abs()-Vec3::ONE).abs().max_element()>0.01
        ||(scale.y.abs()-scale.z.abs()).abs()>0.001||!(0.08..=0.75).contains(&width)
        ||!(0.12..=1.1).contains(&radius)
        ||bounds.center.length()>0.025{return None;}
    let center=frame.local_to_body(global.transform_point(bounds.center.into()).as_dvec3());
    let up=center.try_normalize()?;
    let axle_world=rotation*Vec3::X;
    let axle=(frame.local_to_body(axle_world.as_dvec3())-frame.origin_body()).try_normalize()?;
    let down=-(up-axle*up.dot(axle)).try_normalize()?;
    let low=center+down*f64::from(radius);
    let heading=up.cross(axle).try_normalize()?;
    let (body,snow)=support_contact(world,low,false)?;
    Some(Sample{lane,body,heading,width,snow})
}

pub(super) fn read(world:&World,camera_local:Vec3)->Option<GroundRead>{
    let play=world.get_resource::<NativeSessionPlay>()?;
    let key=key(world,play)?;
    let pilot=world.get_resource::<Pilot>()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;
    let view=world.get_resource::<WorldView>()?;
    let decor=world.get_resource::<GlobalDecorBridge>()?;
    let current=decor.status().view?;
    let center=view.center?;
    let stamp=play.bridge.confirmed_object_read()?.presentation_stamp()?;
    let time=play.bridge.confirmed_world_time()?;
    let source=play.bridge.source_sequence()?;
    let now=world.get_resource::<Time>()?.elapsed_secs_f64();
    let frame=pilot.frame;
    let fleet=world.get_resource::<fleet::Fleet>();
    let gate=world.get_resource::<native_fleet::NativeFleetFrame>();
    if !camera_local.is_finite()||!now.is_finite()||!world.get_resource::<cozy_menu::FieldState>()?.is_hidden()
        ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
        ||fleet.is_some_and(|f|f.garage_open())
        ||!play.history_ready||!play.snow_ready||play.object_scene_frame!=Some(frame)
        ||play.object_stamp!=Some(stamp)||play.object_guest_session!=key.guest
        ||(key.role==SessionRole::Guest&&play.guest_camera_frame!=Some(frame))
        ||!stream.observers_ready()||stream.frame()!=frame||stream.stats().last_error.is_some()
        ||decor.status().error.is_some()||current.frame!=frame||current.stream_tick!=stream.stats().ticks
        ||center.distance_squared(current.observer)>1e-20||decor.applied_presentation().is_none()
        ||decor.applied_presentation()!=decor.decor().presentation_key()
        ||!normal_body_current(play,pilot,stream,Some(decor),world.get_resource::<VerifiedOwnerTreeBank>(),
            world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),gate,fleet,
            world.get_resource::<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>(),
            world.get_resource::<native_fleet::NativeFleetOriginals>())
    {return None;}
    current_frost(world,play)?;
    let observer=frame.local_to_body(camera_local.as_dvec3());
    if !observer.is_finite(){return None;}
    let mut result=GroundRead{key,frame,confirmed_frame:time.confirmed_frame,source,now,observer,
        mode:Mode::Other,foot:None,contacts:Vec::new()};
    if let Some(fleet)=fleet.filter(|f|f.seated()){
        // Only the already verified actually occupied normal LOD0 rig. A
        // parked foot, flying plane, hover skirt and UFO have no tyre witness.
        let gate=gate?;
        let (tier,_,_,alt)=fleet.wood_pose_key()?;
        let rig=gate.current_seat_rig()?;
        if !gate.is_active(play)||!gate.owns_seat(play,fleet)||!alt.is_finite()||alt!=0.
            ||!visible(world,rig)||fleet.hd_wood_world()!=Some(key.world){return Some(result);}
        let (path,names):(&str,&[&str])=match tier{
            0=>("models/waldflotte/front/gelaendewagen_lod0.glb",&["Joint_Wheel_FL","Joint_Wheel_FR","Joint_Wheel_RL","Joint_Wheel_RR"]),
            1=>("models/waldflotte/front/buschflugzeug_lod0.glb",&["Joint_Wheel_ML","Joint_Wheel_MR","Joint_Wheel_N"]),
            2=>("models/waldflotte/front/unimog_lod0.glb",&["Joint_Wheel_FL","Joint_Wheel_FR","Joint_Wheel_RL","Joint_Wheel_RR"]),
            _=>return Some(result),
        };
        let nodes=rig_descendants(world,rig)?;
        result.mode=Mode::Vehicle{rig,tier};
        for (i,name) in names.iter().enumerate(){
            if let Some(wheel)=named_wheel(world,&nodes,name){
                if let Some(contact)=rubber_wheel(world,wheel,frame,path,i as u8){result.contacts.push(contact);}
            }
        }
        return Some(result);
    }
    let body=play.controls.hud(&play.bridge).ok()?.confirmed_local_pose?;
    let foot=DVec3::from_array(body.foot_body);
    let eye=DVec3::from_array(body.camera_origin);
    if !foot.is_finite()||!eye.is_finite()||eye.distance_squared(observer)>0.05*0.05{return None;}
    result.mode=Mode::Foot;result.foot=Some(body);
    if body.grounded&&!native_swim::occupied_hands(world,&body){
        if let Some((point,snow))=support_contact(world,foot,true){
            result.contacts.push(Sample{lane:0,body:point,heading:DVec3::from_array(body.heading),width:0.18,snow});
        }
    }
    Some(result)
}

#[derive(Clone,Copy)]
struct Triangle {p:[DVec3;3],normal:DVec3,token:SurfaceToken}
pub(super) struct SnowPatch {triangles:Vec<Triangle>,center:DVec3}
fn radial_hit(dir:DVec3,p:[DVec3;3],n:DVec3)->Option<(DVec3,DVec3)>{
    let [a,b,c]=p;
    let d=n.dot(dir);
    if !d.is_finite()||d<0.6{return None;}
    let r=a.dot(n)/d;
    if !r.is_finite()||r<=0.{return None;}
    let p=dir*r;
    let e1=b-a;let e2=c-a;let q=p-a;
    let x=e1.dot(e1);let y=e1.dot(e2);let z=e2.dot(e2);
    let denom=x*z-y*y;
    if !denom.is_finite()||denom<=1e-14{return None;}
    let v=(q.dot(e1)*z-q.dot(e2)*y)/denom;
    let w=(q.dot(e2)*x-q.dot(e1)*y)/denom;
    (v>=-1e-7&&w>=-1e-7&&v+w<=1.+1e-7).then_some((p,n))
}
impl SnowPatch {
    pub(super) fn build(world:&World,center:DVec3)->Option<Self>{
        let stream=world.get_resource::<GlobalStreamRender>()?;
        let grid=stream.state().grid();
        let up=center.try_normalize()?;
        let x=up.any_orthonormal_vector();let z=up.cross(x);
        let mut ids=BTreeSet::new();
        for a in [-1.,0.,1.]{for b in [-1.,0.,1.]{
            let guess=center+x*a*MAX_PATCH_M+z*b*MAX_PATCH_M;
            let (support,_)=ground_sample(world,guess)?;
            if world.get_resource::<WorldView>()?.support.blocked(support.ground_position()){return None;}
            ids.insert(grid.cell_for(guess.try_normalize()?)?);
        }}
        if ids.len()>MAX_PATCH_CHUNKS{return None;}
        let assets=world.get_resource::<Assets<Mesh>>()?;
        let mut triangles=Vec::new();
        let mut source_budget=MAX_SOURCE_TRIANGLES;
        for id in ids {
            let (token,origin)=surface_token(world,id,true)?;
            let mesh=assets.get(token.mesh)?;
            if mesh.primitive_topology()!=PrimitiveTopology::TriangleList{return None;}
            let VertexAttributeValues::Float32x3(positions)=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else{return None;};
            let indices=mesh.try_indices_option().ok()??;
            if indices.len()%3!=0||indices.len()/3>source_budget{return None;}
            source_budget-=indices.len()/3;
            let mut visit=|a:usize,b:usize,c:usize|->Option<()>{
                let p=[a,b,c].map(|i|positions.get(i).map(|p|origin+Vec3::from_array(*p).as_dvec3()));
                let [Some(a),Some(b),Some(c)]=p else{return None;};
                if !a.is_finite()||!b.is_finite()||!c.is_finite(){return None;}
                let lo=a.min(b).min(c);let hi=a.max(b).max(c);
                let reach=DVec3::splat(MAX_PATCH_M+0.12);
                if (center+reach).cmplt(lo).any()||(center-reach).cmpgt(hi).any(){return Some(());}
                let Some(normal)=(b-a).cross(c-a).try_normalize()else{return Some(());};
                // Ignore bevel walls/degenerate or non-outward surfaces.
                if normal.dot(up)<0.6{return Some(());}
                if triangles.len()>=MAX_PATCH_TRIANGLES{return None;}
                triangles.push(Triangle{p:[a,b,c],normal,token});Some(())
            };
            match indices{
                Indices::U16(xs)=>for t in xs.chunks_exact(3){visit(usize::from(t[0]),usize::from(t[1]),usize::from(t[2]))?;},
                Indices::U32(xs)=>for t in xs.chunks_exact(3){visit(t[0] as usize,t[1] as usize,t[2] as usize)?;},
            }
        }
        (!triangles.is_empty()).then_some(Self{triangles,center})
    }
    pub(super) fn project(&self,world:&World,guess:DVec3)->Option<(DVec3,DVec3,SurfaceToken)>{
        if !guess.is_finite()||guess.distance_squared(self.center)>MAX_PATCH_M*MAX_PATCH_M{return None;}
        // Each E178 mark checks its full vertices and internal probes. The
        // small patch already proved its dry terrain/support and visible
        // geometry once. Each probe checks canonical snow without resampling
        // expensive terrain fields or scanning authored scene hierarchies.
        let direction=guess.try_normalize()?;
        let play=world.get_resource::<NativeSessionPlay>()?;
        if !global_living_nature::track_has_snow(play.bridge.surface()?,guess){return None;}
        let id=world.get_resource::<GlobalStreamRender>()?.state().grid().cell_for(direction)?;
        self.triangles.iter().filter(|t|t.token.id==id).filter_map(|&t|{
            let (point,normal)=radial_hit(direction,t.p,t.normal)?;
            (point.distance_squared(guess)<=0.08*0.08).then_some((point,normal,t.token))
        }).max_by(|a,b|a.0.length_squared().total_cmp(&b.0.length_squared()))
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn exact_radial_projection_rejects_outside_and_backfaces(){
        let a=DVec3::new(-1.,2000.,-1.);let b=DVec3::new(0.,2000.,1.);let c=DVec3::new(1.,2000.,-1.);
        assert_eq!(radial_hit(DVec3::Y,[a,b,c],DVec3::Y).unwrap().0,DVec3::Y*2000.);
        assert!(radial_hit(DVec3::new(0.01,1.,0.).normalize(),[a,b,c],DVec3::Y).is_none());
        assert!(radial_hit(DVec3::Y,[a,b,c],-DVec3::Y).is_none());
    }
}
