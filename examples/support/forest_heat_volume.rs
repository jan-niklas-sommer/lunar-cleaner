//! E253 conservative present-time local shadowless light proof. No picking,
//! thaw, model mutation or other simulation. Unknown geometry means no lamp.
use super::*;
use bevy::{asset::AssetId,camera::primitives::{Aabb,MeshAabb},math::Affine3A,
    mesh::{PrimitiveTopology,VertexAttributeValues}};
use global_heat_lighting::{required_open_radius,EffectLightSource,EffectLightContact,HeatObservation,HeatOwner};
use global_tool_presentation::{MountedToolRead,ToolSubmission,NativeObjectStrokeRead,NativeObjectStrokePermit};
use preview_scene_contact::TreeSurface;
use global_object_frost::{ActiveObjectGeometry,ObjectFrostContact,ObjectSurface,VegetationFrostAttachment};
use global_decor_render::{DecorBaseSlot,DecorBodyPose,DecorCurrentLod,DecorFrostSlot,DecorIdentity};
use std::collections::VecDeque;

const MAX_TAGGED_MESHES:usize=12_288;
const MAX_SCANNED_MESHES:usize=24_576;
const MAX_FALLBACK_VERTICES:usize=100_000;
const MAX_PARENT_DEPTH:usize=48;
const MAX_TERRAIN_TRIANGLES:usize=32_768;
const TERRAIN_CACHE_SLOTS:usize=6;
const TRIANGLES_PER_BLOCK:usize=64;
const RECEIVER_TOL_M:f32=0.02;
// The shared Sculpt projects impact vertices >= 1 mm in front of its
// plane. Only the exact receiver's own proven geometry below 0.5 mm may
// use this tighter exemption; no generic decorative-object tolerance.
const OBJECT_RECEIVER_TOL_M:f32=0.0005;
const MAX_OBJECT_TRIANGLES:usize=32_768;
// Old same-point contact accent may differ by the presenter's allowed 2 mm
// point/normal offset. Cover that whole existing visual envelope as well.
const BOUND_MARGIN_M:f32=0.025;
fn fx_proof_trace()->bool{
    static TRACE:std::sync::OnceLock<bool>=std::sync::OnceLock::new();
    *TRACE.get_or_init(||std::env::var_os("FOREST_HEAT_VISUAL_PROOF").is_some()||std::env::var_os("FOREST_TOOL_VFX_PROOF_TRACE").is_some())
}
fn fx_mask<const N:usize>(values:[bool;N])->u32{values.into_iter().enumerate().fold(0,|m,(i,v)|m|if v{1<<i}else{0})}


/// Actual first-hit, current rendered per-object geometry. Not derivable
/// from wire coordinates, a DecorId alone, or a guessed receiving plane.
#[derive(Clone,Copy)]
pub(crate) struct ObjectPaintReceiver{geometry:ActiveObjectGeometry,mesh:AssetId<Mesh>,frame:LocalFrame,
    point:Vec3,normal:Vec3,source:u64,revision:u64}
impl ObjectPaintReceiver{
    pub(crate) fn from_contact(world:&World,frame:LocalFrame,hit:ObjectFrostContact,source:u64,revision:u64)->Option<Self>{
        let geometry=hit.geometry;
        if hit.site.id!=geometry.id||hit.site.surface!=geometry.surface||geometry.surface==ObjectSurface::VegetationSource{return None;}
        let point=frame.body_to_local(hit.live_body_point).as_vec3();
        let normal=frame.vector_to_local(hit.body_normal).as_vec3().try_normalize()?;
        let value=Self{geometry,mesh:world.get::<Mesh3d>(geometry.mesh)?.0.id(),frame,point,normal,source,revision};
        value.current(world,frame).then_some(value)
    }
    pub(crate) fn same_geometry(self,other:Self)->bool{
        self.geometry==other.geometry&&self.mesh==other.mesh&&self.frame==other.frame&&self.source==other.source&&self.revision==other.revision
    }
    /// The existing local Animate may retain a tiny matched fade. Bind the
    /// EXACT plane its Sculpt will use, only within the genuine current hit's
    /// tolerance. Actual triangles must still clear this actual draw plane.
    pub(crate) fn for_stroke_plane(mut self,point:Vec3,normal:Vec3)->Option<Self>{
        let normal=normal.try_normalize()?;
        if !point.is_finite()||point.distance(self.point)>0.002||normal.dot(self.normal)<0.9995{return None;}
        self.point=point;self.normal=normal;Some(self)
    }
    fn current(self,world:&World,frame:LocalFrame)->bool{
        let e=self.geometry.mesh;let expected=e.to_bits();
        self.frame==frame&&self.point.is_finite()&&self.normal.is_finite()
            &&global_object_frost::active_geometry(world,e).ok()==Some(self.geometry)
            &&world.get::<Mesh3d>(e).is_some_and(|h|h.0.id()==self.mesh)
            &&matches!(world.get::<SceneContactTag>(e),Some(SceneContactTag::SnowSurface(token)|SceneContactTag::ShaderVertexAlpha(token)) if *token==expected)
            &&world.get::<InheritedVisibility>(e).is_some_and(|v|v.get())&&actual_ancestor_visibility(world,e)==Some(true)
            &&current_transform(world,e).is_some()
            &&world.get::<VegetationFrostAttachment>(e).is_none_or(|a|a.id==self.geometry.id&&a.source_scene==self.geometry.scene&&a.produced_frame==frame)
            &&world.get_resource::<NativeSessionPlay>().is_some_and(|p|p.bridge.source_sequence()==Some(self.source)
                &&p.object_stamp.is_some_and(|m|m.revision==self.revision))
    }
}
/// A bounded optical envelope for a genuine remote event. Only an exact
/// re-proven ground receiver permits terrain exclusion. An actual object
/// receiver permits its own strict behind-plane geometry, never terrain.
#[derive(Clone,Copy)]
pub(crate) struct RemotePaintVolume{pub center:Vec3,pub radius:f32,pub ground:Option<(Vec3,Vec3)>,pub object:Option<ObjectPaintReceiver>}
/// Actual local configured selection, separate from a remote observer's
/// V9/V10/V13 lease. Only exact current local Solo/Host or authenticated
/// own Guest V10 may submit positive object paint in this scope.
#[derive(Clone,Copy)]
pub(crate) struct LocalConfiguredPaintScope{
    pub world:replica::WorldIdentity,pub source:u64,pub marks:global_object_frost::ObjectPresentationStamp,
    pub frame:LocalFrame,pub index:usize,pub guest:Option<(transport::SessionBinding,transport::GuestEquipment)>,
}
/// Actual native local direct actor; own Guest V8 and V9 are distinct from
/// remote subscriptions. Legacy Solo may have no network/extended identity.
#[derive(Clone,Copy)]
pub(crate) struct LocalDirectPaintScope{
    pub role:SessionRole,pub world:Option<replica::WorldIdentity>,pub source:u64,pub marks:global_object_frost::ObjectPresentationStamp,
    pub frame:LocalFrame,pub index:usize,pub guest:Option<(transport::SessionBinding,Option<transport::GuestEquipment>)>,
}
/// Actual remote selected actor namespace; never cast V13 Host equipment
/// into the negotiated Guest equipment lane.
#[derive(Clone,Copy)]
pub(crate) enum RemoteLightActor{Guest(transport::GuestEquipment),Host{host_session:u64,equipped:transport::RemoteHostToolEquipment}}
#[derive(Clone,Copy)]
pub(crate) struct RemoteLightScope{
    pub binding:transport::SessionBinding,pub actor:RemoteLightActor,pub source:u64,pub marks:global_object_frost::ObjectPresentationStamp,
    pub frame:LocalFrame,pub primary_tip:Vec3,
}
#[derive(Clone,Copy)]
pub(crate) enum EffectLightScope{LocalConfigured(LocalConfiguredPaintScope),Remote(RemoteLightScope)}
#[derive(Clone,Copy)]
pub(crate) enum EffectLightReceiver{Ground,Object(ObjectPaintReceiver)}
#[derive(Clone,Copy)]
pub(crate) struct EffectContactRead{pub actual:EffectLightContact,pub receiver:EffectLightReceiver}
/// One genuine submitted visible source/positive receiver candidate for one
/// selected actor, consumed once by the native shared light owner. These
/// fields are not permissions: actual current separate art-radius proofs
/// below must succeed before a core HeatObservation can be produced.
#[derive(Clone,Copy)]
pub(crate) struct EffectLightRequest{
    pub owner:HeatOwner,pub tool:&'static str,pub scope:EffectLightScope,
    pub source:Option<EffectLightSource>,pub contact:Option<EffectContactRead>,
}
/// Noncloneable current original-mount proof acquired while NativeVisualSession
/// is still installed. Consume immediately in its exclusive cache scope;
/// the actual scope/scene/source/marks are checked again there without
/// looking for the deliberately scoped-out NativeVisualSession resource.
pub(crate) struct VerifiedEffectLightRequest(EffectLightRequest);
impl EffectLightRequest{
    pub(crate) fn verify_original_scope(self,world:&World)->Option<VerifiedEffectLightRequest>{
        let original=match self.scope{
            EffectLightScope::LocalConfigured(s)=>world.get_resource::<MountedToolRead>().is_some_and(|m|m.id==Some(self.tool)&&m.frame==Some(s.frame))
                &&global_tool_presentation::actual_mounted_root(world,self.tool).is_some(),
            EffectLightScope::Remote(s)=>remote_effect_original_current(world,s),
        };
        original.then_some(VerifiedEffectLightRequest(self))
    }
}
/// The neutral plume uses a freshly proved receiver point, not the retained
/// animation target. Its conservative envelope stops strictly in front of
/// the actual receiving plane and never lengthens the previous draw.
fn neutral_prefix_length(start:Vec3,old_end:Vec3,point:Vec3,width:f32,max_len:f32)->Option<(Vec3,f32)>{
    let dir=(point-start).try_normalize()?;
    if !width.is_finite()||width<=0.{return None;}
    let envelope=width*3.4;
    // The full receiving plane is irrelevant to neutral air paint. The
    // real fresh first receiver and checked local open segment bound it.
    let length=(point.distance(start)-envelope-BOUND_MARGIN_M-0.02)
        .min(start.distance(old_end)-0.001).min(max_len);
    (length.is_finite()&&length>0.015).then_some((dir,length))
}
#[derive(Default,Clone,Copy)]
pub(super) struct OpenHeatVolumes {pub source_open:bool,pub contact_open:bool,pub source_region:Option<OpenSourceRegion>}
/// Exact exposed portion of the already proven source sphere. Do not treat
/// its exempt ground half-space as open air for an optical effect.
#[derive(Clone,Copy)]
pub(super) struct OpenSourceRegion(Sphere);
impl OpenSourceRegion {
    pub(super) fn center(self)->Vec3 {self.0.center}
    pub(super) fn radius(self)->f32 {self.0.radius-BOUND_MARGIN_M}
    pub(super) fn contains(self,point:Vec3)->bool {
        point.is_finite()&&point.distance_squared(self.0.center)<self.radius().powi(2)
            &&self.0.receiver.is_some_and(|(p,n)|(point-p).dot(n)>RECEIVER_TOL_M+0.02)
    }
}
#[derive(Clone,Copy)]
struct Box3 {lo:Vec3,hi:Vec3}
impl Box3 {
    fn from_aabb(a:Aabb)->Option<Self>{
        let c=Vec3::from(a.center);let h=Vec3::from(a.half_extents);
        (c.is_finite()&&h.is_finite()&&h.min_element()>=0.).then_some(Self{lo:c-h,hi:c+h})
    }
    fn points(points:impl IntoIterator<Item=Vec3>)->Option<Self>{
        let mut lo=Vec3::splat(f32::INFINITY);let mut hi=Vec3::splat(f32::NEG_INFINITY);
        for p in points {if !p.is_finite(){return None;}lo=lo.min(p);hi=hi.max(p);}
        (lo.is_finite()&&hi.is_finite()).then_some(Self{lo,hi})
    }
    fn transformed(self,a:Affine3A)->Option<Self>{
        Self::points((0..8).map(|i|a.transform_point3(Vec3::new(
            if i&1==0{self.lo.x}else{self.hi.x},if i&2==0{self.lo.y}else{self.hi.y},if i&4==0{self.lo.z}else{self.hi.z}))))
    }
    fn overlaps(self,s:Sphere)->bool{s.center.distance_squared(s.center.clamp(self.lo,self.hi))<=s.radius*s.radius}
    fn max_plane(self,p:Vec3,n:Vec3)->f32{let center=(self.lo+self.hi)*0.5;let half=(self.hi-self.lo)*0.5;(center-p).dot(n)+half.dot(n.abs())}
}
#[derive(Clone,Copy)]
struct Sphere {center:Vec3,radius:f32,receiver:Option<(Vec3,Vec3)>,object:Option<ObjectPaintReceiver>}
impl Sphere {
    fn new(center:Vec3,radius:f32,receiver:Vec3,normal:Vec3)->Option<Self>{
        let normal=normal.try_normalize()?;
        (center.is_finite()&&receiver.is_finite()&&radius.is_finite()&&radius>0.
            && (center-receiver).dot(normal)>RECEIVER_TOL_M).then_some(Self{center,radius:radius+BOUND_MARGIN_M,receiver:Some((receiver,normal)),object:None})
    }
    /// A short neutral original breath cloud has no receiver at all. Never
    /// insert a fictitious plane just to make a surrounding obstacle clear.
    fn neutral(center:Vec3,radius:f32)->Option<Self>{
        (center.is_finite()&&radius.is_finite()&&radius>0.&&radius<=0.30)
            .then_some(Self{center,radius:radius+BOUND_MARGIN_M,receiver:None,object:None})
    }
    fn overlaps_ground_bound(self,bound:Box3)->bool{
        bound.overlaps(self)&&self.receiver.is_none_or(|(p,n)|bound.max_plane(p,n)>RECEIVER_TOL_M)
    }
    fn overlaps_ground_triangle(self,bound:Box3,points:[Vec3;3])->bool{
        bound.overlaps(self)&&self.receiver.is_none_or(|(p,n)|points.iter().any(|q|(*q-p).dot(n)>RECEIVER_TOL_M))
    }
}
// Pinned Bevy may have extracted CPU attributes/indices from MAIN_WORLD.
// A missing live mesh witness is unknown, not an accessor panic or open air.
fn checked_vertex_count(mesh:&Mesh)->Option<usize>{mesh.try_attributes().ok()?.map(|(_,v)|v.len()).min()}
struct TerrainBlock {bound:Box3,triangles:Vec<[Vec3;3]>}
struct TerrainMesh {id:AssetId<Mesh>,vertices:usize,indices:usize,blocks:Vec<TerrainBlock>}
/// Only native stream/snow owner immutable meshes are cached. Their handles are
/// replaced for LOD/thaw; no object, root transform or visibility is cached
/// across frames. Cache is scoped to the real native lifetime and bounded.
#[derive(Default)]
pub(super) struct HeatVolumeProbe {generation:Option<u64>,terrain:VecDeque<TerrainMesh>}
impl HeatVolumeProbe {
    pub(super) fn clear(&mut self){*self=Self::default();}
    fn terrain_mesh(&mut self,mesh:&Mesh,id:AssetId<Mesh>,budget:&mut usize)->Option<&TerrainMesh>{
        let vertices=checked_vertex_count(mesh)?;let source_indices=mesh.try_indices().ok()?;let indices=source_indices.len();
        if let Some(i)=self.terrain.iter().position(|c|c.id==id&&c.vertices==vertices&&c.indices==indices){return self.terrain.get(i);}
        if mesh.primitive_topology()!=PrimitiveTopology::TriangleList||indices%3!=0||indices==0{return None;}
        let count=indices/3;
        if count>MAX_TERRAIN_TRIANGLES||count>*budget{return None;}*budget-=count;
        let VertexAttributeValues::Float32x3(positions)=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else{return None;};
        let mut blocks=Vec::new();let mut triangles=Vec::with_capacity(TRIANGLES_PER_BLOCK);
        let mut ids=source_indices.iter();
        for _ in 0..count {
            let t=[Vec3::from_array(*positions.get(ids.next()?)?),Vec3::from_array(*positions.get(ids.next()?)?),Vec3::from_array(*positions.get(ids.next()?)?)];
            if t.iter().any(|p|!p.is_finite()){return None;}
            triangles.push(t);
            if triangles.len()==TRIANGLES_PER_BLOCK {
                let bound=Box3::points(triangles.iter().flatten().copied())?;
                blocks.push(TerrainBlock{bound,triangles:std::mem::replace(&mut triangles,Vec::with_capacity(TRIANGLES_PER_BLOCK))});
            }
        }
        if !triangles.is_empty(){let bound=Box3::points(triangles.iter().flatten().copied())?;blocks.push(TerrainBlock{bound,triangles});}
        self.terrain.retain(|c|c.id!=id);if self.terrain.len()>=TERRAIN_CACHE_SLOTS{self.terrain.pop_front();}
        self.terrain.push_back(TerrainMesh{id,vertices,indices,blocks});self.terrain.back()
    }
    /// Call in the current propagated native PostUpdate scene, after its real
    /// object owner. direct_ground must come from the actual prepared Ground
    /// contact (not a ray/normal reconstructed to guess a hit).
    pub(super) fn prove(&mut self,world:&mut World,generation:u64,frame:LocalFrame,
        prepared:&ToolSubmission,mounted:MountedToolRead,direct_ground:bool,guest_direct_current:bool)->OpenHeatVolumes {
        if self.generation!=Some(generation){self.clear();self.generation=Some(generation);}
        let Some(vol)=required_open_radius(prepared.sample.id) else{return OpenHeatVolumes::default();};
        if generation==0||!prepared.sample.equipped||mounted.id!=Some(prepared.sample.id)||mounted.frame!=Some(frame){return OpenHeatVolumes::default();}
        let (source,contact)=match scene_spheres(world,frame,prepared,mounted,direct_ground,guest_direct_current,vol){Some(s)=>s,None=>return OpenHeatVolumes::default()};
        let mut open=solid_clearance(world,[source,contact]);
        let mut build_budget=MAX_TERRAIN_TRIANGLES;
        let mut inspect_budget=MAX_TERRAIN_TRIANGLES;
        for (i,s) in [source,contact].into_iter().enumerate(){
            if open[i]{open[i]=s.is_some_and(|s|self.terrain_clearance(world,frame,s,&mut build_budget,&mut inspect_budget));}
        }
        OpenHeatVolumes{source_open:open[0],contact_open:open[1],source_region:if open[0]{source.map(OpenSourceRegion)}else{None}}
    }
    /// Current neutral (no-hit) Hauch volume only. Reuses this exact same
    /// bounded solid scan and earth/snow mesh cache after the actual native
    /// Host or confirmed V11 Guest object's/book visibility; there is no
    /// receiver-plane exemption or writable gameplay state.
    pub(super) fn prove_neutral(&mut self,world:&mut World,generation:u64,frame:LocalFrame,center:Vec3,radius:f32)->bool {
        if generation==0{return false;}
        if self.generation!=Some(generation){self.clear();self.generation=Some(generation);}
        let Some(s)=Sphere::neutral(center,radius)else{return false;};
        if !neutral_scene_current(world,frame,s){return false;}
        if !solid_clearance(world,[Some(s),None])[0]{return false;}
        let mut build_budget=MAX_TERRAIN_TRIANGLES;let mut inspect_budget=MAX_TERRAIN_TRIANGLES;
        self.terrain_clearance(world,frame,s,&mut build_budget,&mut inspect_budget)
    }
    /// E255 cosmetic neutral sphere: actual same-frame exposed flower and
    /// confirmed local foot/exterior for Solo/Host/Guest. Independent of
    /// remote tool/breath subscriptions and never grants a heat permission.
    pub(super) fn prove_butterfly(&mut self,world:&mut World,generation:u64,
        request:flower_pollen::ButterflyRequest,weather:&global_weather::ForestWeatherFrame)->bool {
        if generation==0||request.radius>0.24{return false;}
        if self.generation!=Some(generation){self.clear();self.generation=Some(generation);}
        let Some(s)=Sphere::neutral(request.frame.body_to_local(request.center_body).as_vec3(),request.radius)else{return false;};
        if !butterfly_scene_current(world,request,weather,s){return false;}
        // Reuse the same bounded current solid/terrain witness. No receiver
        // exception, no object-exemption or second scene query implementation.
        if !solid_clearance(world,[Some(s),None])[0]{return false;}
        let mut build_budget=MAX_TERRAIN_TRIANGLES;let mut inspect_budget=MAX_TERRAIN_TRIANGLES;
        self.terrain_clearance(world,request.frame,s,&mut build_budget,&mut inspect_budget)
    }
    /// E255 actual crown bird, same one native neutral sphere/cache and
    /// bounded source/terrain proof as the flower butterfly. Its own exact
    /// current exposed original split crown must pass first; no crown or
    /// receiver exemption and no independent local heat/physics authority.
    pub(super) fn prove_crown_bird(&mut self,world:&mut World,generation:u64,
        request:native_bird::CrownBirdRequest,weather:&global_weather::ForestWeatherFrame)->bool {
        if generation==0||request.radius.to_bits()!=0.24f32.to_bits(){return false;}
        if self.generation!=Some(generation){self.clear();self.generation=Some(generation);}
        let Some(s)=Sphere::neutral(request.frame.body_to_local(request.center_body).as_vec3(),request.radius)else{return false;};
        let focused={let mut windows=world.query_filtered::<&Window,With<PrimaryWindow>>();windows.single(world).ok().is_some_and(|w|w.focused)};
        let camera_active={let mut cameras=world.query_filtered::<&Camera,With<GlobalCamera>>();cameras.single(world).ok().is_some_and(|c|c.is_active)};
        if !focused||!camera_active||!crown_bird_scene_current(world,request,weather,s){return false;}
        if !solid_clearance(world,[Some(s),None])[0]{return false;}
        let mut build_budget=MAX_TERRAIN_TRIANGLES;let mut inspect_budget=MAX_TERRAIN_TRIANGLES;
        self.terrain_clearance(world,request.frame,s,&mut build_budget,&mut inspect_budget)
    }
    /// The at-most-two actual remote outlet/path/accent envelopes share the
    /// existing solid scan and terrain budget. Actual object reception uses
    /// only its own current geometry, a stricter plane and bounded triangles.
    /// Dry-air/unknown paths get no exemption; unknown is never open.
    pub(super) fn prove_remote_paint(&mut self,world:&mut World,generation:u64,frame:LocalFrame,
        volumes:[Option<RemotePaintVolume>;2])->[bool;2]{
        if generation==0{return [false;2];}
        if self.generation!=Some(generation){self.clear();self.generation=Some(generation);}
        let spheres=volumes.map(|v|v.and_then(|v|{
            if !v.center.is_finite()||!v.radius.is_finite()||v.radius<=0.||v.radius>5.75{return None;}
            let s=match(v.ground,v.object){
                (Some((point,normal)),None)=>Sphere::new(v.center,v.radius,point,normal)?,
                (None,Some(object)) if object.current(world,frame)
                    &&(v.center-object.point).dot(object.normal)>RECEIVER_TOL_M=>
                    Sphere{center:v.center,radius:v.radius+BOUND_MARGIN_M,receiver:None,object:Some(object)},
                (None,None)=>Sphere{center:v.center,radius:v.radius+BOUND_MARGIN_M,receiver:None,object:None},
                _=>return None,
            };
            remote_tool_scene_current(world,frame,s).then_some(s)
        }));
        self.prove_paint_spheres(world,frame,spheres)
    }
    /// Same geometric proof/cache as remote paint, but the LOCAL configured
    /// actor has its own authenticated selection/scene. Never borrow V13 or
    /// V11 readiness. Only an actual object receiving plane is accepted.
    pub(super) fn prove_local_configured_objects(&mut self,world:&mut World,generation:u64,scope:LocalConfiguredPaintScope,
        volumes:[Option<RemotePaintVolume>;2])->[bool;2]{
        if generation==0{return [false;2];}
        if self.generation!=Some(generation){self.clear();self.generation=Some(generation);}
        let spheres=volumes.map(|v|v.and_then(|v|{
            let object=v.object?;
            if v.ground.is_some()||!v.center.is_finite()||!v.radius.is_finite()||v.radius<=0.||v.radius>5.75
                ||!object.current(world,scope.frame)||(v.center-object.point).dot(object.normal)<=RECEIVER_TOL_M{return None;}
            let s=Sphere{center:v.center,radius:v.radius+BOUND_MARGIN_M,receiver:None,object:Some(object)};
            local_configured_scene_current(world,scope,s).then_some(s)
        }));
        self.prove_paint_spheres(world,scope.frame,spheres)
    }
    /// Actual current native direct strokes only, same strict object plane
    /// proof as configured and remote. No new query/renderer or cache.
    pub(super) fn prove_local_direct_objects(&mut self,world:&mut World,generation:u64,scope:LocalDirectPaintScope,
        volumes:[Option<RemotePaintVolume>;2])->[bool;2]{
        if generation==0{return [false;2];}
        if self.generation!=Some(generation){self.clear();self.generation=Some(generation);}
        let spheres=volumes.map(|v|v.and_then(|v|{
            let object=v.object?;
            if v.ground.is_some()||!v.center.is_finite()||!v.radius.is_finite()||v.radius<=0.||v.radius>5.75
                ||!object.current(world,scope.frame)||(v.center-object.point).dot(object.normal)<=RECEIVER_TOL_M{return None;}
            let s=Sphere{center:v.center,radius:v.radius+BOUND_MARGIN_M,receiver:None,object:Some(object)};
            local_direct_scene_current(world,scope,s).then_some(s)
        }));
        self.prove_paint_spheres(world,scope.frame,spheres)
    }
    /// One actual direct animated stroke, two possible optical routes. The
    /// old complete object plane proof is unchanged. If it cannot establish
    /// the entire effect, prove a bounded receiver-neutral prefix on the
    /// freshly witnessed receiver ray, with no normal/hot/impact permission.
    /// Four short covering spheres plus one small fallback per outlet share
    /// one bounded scene scan and terrain budget; no whole-world query per segment.
    pub(super) fn prove_local_direct_stroke_paths(&mut self,world:&mut World,generation:u64,scope:LocalDirectPaintScope,
        strokes:[Option<NativeObjectStrokeRead>;2],receiver:ObjectPaintReceiver,allow_full:bool,allow_neutral:bool,clear_muzzle_ends:[Option<Vec3>;2])->[Option<NativeObjectStrokePermit>;2]{
        if generation==0||!receiver.current(world,scope.frame){if fx_proof_trace(){println!("E353_FX_PATH reject=receiver_current generation={generation}");}return [None;2];}
        if self.generation!=Some(generation){self.clear();self.generation=Some(generation);}
        let pending=world.get_resource::<NativeSessionPlay>().is_some_and(|p|
            scope.role==SessionRole::Solo&&!p.snow_ready&&native_visuals::current_pending_direct_scene(world,p,scope.frame));
        let ordinary=world.get_resource::<NativeSessionPlay>().is_some_and(|p|
            scope.role==SessionRole::Solo&&p.snow_ready);
        // The accepted current selected local object/held read is proved by
        // the native caller. Here a neutral muzzle path needs its local
        // current scope only, not the distant receiver's entire art envelope.
        let neutral_scope=allow_neutral&&(ordinary||pending)&&world.get_resource::<MountedToolRead>()
            .and_then(|m|m.outlet_local).is_some_and(|center|local_direct_scene_current_policy(world,scope,
                Sphere{center,radius:BOUND_MARGIN_M,receiver:None,object:None},pending));
        let mut spheres=[None;12];
        let mut neutral=[[None;2];2];let mut ray_fallback=[None;2];
        for (i,s) in strokes.into_iter().enumerate(){
            let Some(s)=s else{continue;};let offset=i*6;
            if !s.start.is_finite()||!s.end.is_finite()||!s.width.is_finite()||s.width<=0.{continue;}
            let len=s.start.distance(s.end);
            if !len.is_finite()||len<=0.015{continue;}
            // No relaxation of impact/light plane or whole-envelope bounds.
            if let Some(object)=allow_full.then(||receiver.for_stroke_plane(s.end,s.normal)).flatten(){
                let radius=len*0.5+s.width*3.4;let center=(s.start+s.end)*0.5;
                if radius<=5.75&&(center-object.point).dot(object.normal)>RECEIVER_TOL_M{
                    let sphere=Sphere{center,radius:radius+BOUND_MARGIN_M,receiver:None,object:Some(object)};
                    if local_direct_scene_current(world,scope,sphere){spheres[offset]=Some(sphere);}
                }
            }
            // The late caller also queried the actual current muzzle ray
            // against canonical terrain and visible scene. If the wider
            // local volume is unavailable, the depth-tested small optical
            // core can follow that proven short segment, without any light,
            // detached material, receiver plane or hit interpretation.
            if allow_neutral&&scope.role==SessionRole::Solo&&scope.guest.is_none(){
                if let Some(end)=clear_muzzle_ends[i]{
                    let delta=end-s.start;let distance=delta.length();
                    if let Some(dir)=(receiver.point-s.start).try_normalize(){
                        let along=delta.dot(dir);
                        if end.is_finite()&&distance>0.015&&distance<=0.6001&&distance<len
                            &&along>0.&&along+0.001<receiver.point.distance(s.start)
                            &&(delta-dir*along).length()<=0.002{
                            ray_fallback[i]=Some(NativeObjectStrokePermit::NeutralPrefix{end,width:s.width.min(0.08),ray_only:true});
                        }
                    }
                }
            }
            // Never retain an old animation endpoint. The actual current
            // receiver line from this outlet stops before its first hit.
            // Keep each candidate's radius no wider than the original stroke.
            if !neutral_scope{continue;}
            for (choice,(width,max_len,parts)) in [(s.width.min(0.20),4.0,4usize),(s.width.min(0.08),0.60,1usize)].into_iter().enumerate(){
                let envelope=width*3.4;
                let Some((dir,length))=neutral_prefix_length(s.start,s.end,receiver.point,width,max_len)else{continue;};
                let end=s.start+dir*length;
                let base=offset+if choice==0{1}else{5};
                let segment=length/parts as f32;
                let mut valid=true;
                for part in 0..parts{
                    let sphere=Sphere{center:s.start+dir*(segment*(part as f32+0.5)),radius:segment*0.5+envelope+BOUND_MARGIN_M,receiver:None,object:None};
                    let dry=world.get_resource::<WorldView>().zip(world.get_resource::<NativeSessionPlay>()).is_some_and(|(v,p)|
                        scope.frame.local_to_body(sphere.center.as_dvec3()).try_normalize().is_some_and(|d|
                            v.terrain.sample(d).is_some_and(|g|g.water==terrain::WaterKind::Dry)
                                &&p.bridge.surface().is_some_and(|f|f.frost_at(d).is_some())));
                    if !dry||sphere.center.length()+sphere.radius>8.{valid=false;break;}
                    spheres[base+part]=Some(sphere);
                }
                if valid{neutral[i][choice]=Some(NativeObjectStrokePermit::NeutralPrefix{end,width,ray_only:false});}
                else{for part in 0..parts{spheres[base+part]=None;}}
            }
        }
        let mut open=solid_clearance(world,spheres);
        let candidates=fx_mask(spheres.map(|s|s.is_some()));let solid=fx_mask(open);
        let mut build=MAX_TERRAIN_TRIANGLES;let mut inspect=MAX_TERRAIN_TRIANGLES;
        for (i,s) in spheres.into_iter().enumerate(){
            if i%6!=0&&open[i-i%6]{continue;} // complete original proved, no extra terrain walk
            if open[i]{open[i]=s.is_some_and(|s|self.terrain_clearance_policy(world,scope.frame,s,&mut build,&mut inspect,pending&&i%6!=0,fx_proof_trace()));}
        }
        if fx_proof_trace(){println!("E353_FX_PATH full={allow_full} neutral={allow_neutral} ordinary={ordinary} pending={pending} neutral_scope={neutral_scope} candidates={candidates:03x} solid={solid:03x} terrain={:03x} ray={:x}",fx_mask(open),fx_mask(ray_fallback.map(|r|r.is_some())));}
        std::array::from_fn(|i|{
            let base=i*6;
            if open[base]{Some(NativeObjectStrokePermit::Full)}
            else if open[base+1..base+5].iter().all(|v|*v){neutral[i][0]}
            else if open[base+5]{neutral[i][1]}else{ray_fallback[i]}
        })
    }
    /// The actual late first receiver changed to a known positive blocker
    /// or genuine miss after the same frame's earlier Object Animate. The
    /// old guarded slot publishes only a freshly queried muzzle segment;
    /// no old ObjectPaintReceiver, plane, impact, light or gameplay result.
    pub(super) fn prove_local_direct_transition_paths(&mut self,world:&mut World,generation:u64,scope:LocalDirectPaintScope,
        strokes:[Option<NativeObjectStrokeRead>;2],clear_muzzle_ends:[Option<Vec3>;2],target_local:Vec3)->[Option<NativeObjectStrokePermit>;2]{
        if generation==0||!target_local.is_finite()||scope.role!=SessionRole::Solo||scope.guest.is_some(){return [None;2];}
        if self.generation!=Some(generation){self.clear();self.generation=Some(generation);}
        let current=world.get_resource::<NativeSessionPlay>().is_some_and(|p|
            p.bridge.role()==scope.role&&p.bridge.extended_world_identity()==scope.world
            &&p.bridge.source_sequence()==Some(scope.source)&&p.object_stamp==Some(scope.marks)
            &&p.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())==Some(scope.marks)
            &&p.object_scene_frame==Some(scope.frame)&&p.history_ready&&!p.fatal_visual&&p.bridge.fault().is_none()&&!p.shop
            &&p.bridge.economy().is_some_and(|e|e.selected_index()==scope.index&&e.selected().supported
                &&matches!(&e.selected().effect,preview_economy::ForestHeatEffect::Direct)
                &&!matches!(e.selected().id.as_str(),"atem"|"feuerstock")));
        let mount=world.get_resource::<MountedToolRead>();
        if !current||mount.is_none_or(|m|m.frame!=Some(scope.frame)||m.id!=transport::EQUIPMENT_IDS.get(scope.index).copied()){return [None;2];}
        let permits=std::array::from_fn(|i|{
            let s=strokes[i]?;let end=clear_muzzle_ends[i]?;
            if i==0&&mount?.outlet_local!=Some(s.tip)||!s.width.is_finite()||s.width<=0.{return None;}
            let delta=end-s.start;let len=delta.length();let ray=(target_local-s.start).try_normalize()?;
            let along=delta.dot(ray);
            if !end.is_finite()||!len.is_finite()||len<=0.015||len>0.6001||len>=s.start.distance(s.end)
                ||along<=0.||along+0.001>=s.start.distance(target_local)||(delta-ray*along).length()>0.002{return None;}
            Some(NativeObjectStrokePermit::NeutralTransition{end,width:s.width.min(0.08)})
        });
        if fx_proof_trace(){println!("E353_FX_TRANSITION ray={:x}",fx_mask(permits.map(|p|p.is_some())));}
        permits
    }
    /// Separate exact art contact-light volume for the same actually
    /// current direct receiver already admitted to the original paint.
    /// A smaller verified stroke sphere is not evidence for the lamp.
    pub(super) fn prove_direct_object_contact_light(&mut self,world:&mut World,generation:u64,scope:LocalDirectPaintScope,
        id:&str,receiver:ObjectPaintReceiver,point_body:DVec3,normal_body:DVec3)->bool{
        if transport::EQUIPMENT_IDS.get(scope.index).copied()!=Some(id){return false;}
        let Some(art)=required_open_radius(id)else{return false;};
        let Some(normal)=normal_body.try_normalize()else{return false;};
        let point=scope.frame.body_to_local(point_body).as_vec3();let n=scope.frame.vector_to_local(normal).as_vec3();
        let Some(object)=receiver.for_stroke_plane(point,n)else{return false;};
        let center=scope.frame.body_to_local(point_body+normal*art.contact_offset_m).as_vec3();
        self.prove_local_direct_objects(world,generation,scope,[Some(RemotePaintVolume{center,radius:art.contact_radius_m,ground:None,object:Some(object)}),None])[0]
    }
    /// Current independently sized art light volumes for one selected
    /// actually presented effect. Do not copy the paint radius or use an
    /// old contact. Same solid/terrain/cache/strict object proof as before.
    pub(super) fn prove_effect_light(&mut self,world:&mut World,generation:u64,verified:VerifiedEffectLightRequest)->Option<HeatObservation>{
        let req=verified.0;
        if generation==0||req.owner.mount==0{return None;}
        if self.generation!=Some(generation){self.clear();self.generation=Some(generation);}
        let(frame,index,actor)=match req.scope{
            EffectLightScope::LocalConfigured(s)=>(s.frame,s.index,1),
            EffectLightScope::Remote(s)=>(s.frame,match s.actor{RemoteLightActor::Guest(e)=>usize::from(e.index),RemoteLightActor::Host{equipped,..}=>usize::from(equipped.index)},2),
        };
        if req.owner.actor!=actor||transport::EQUIPMENT_IDS.get(index).copied()!=Some(req.tool){return None;}
        let art=required_open_radius(req.tool)?;
        let current=|sphere:Sphere|match req.scope{
            EffectLightScope::LocalConfigured(s)=>local_configured_scene_current(world,s,sphere),
            EffectLightScope::Remote(s)=>remote_effect_scene_current(world,s,sphere),
        };
        // Actual dry ground under the current visible source may establish
        // only its existing conservative terrain-receiver half space, just
        // as a local mount lamp. No decorative plane or source fabricated.
        let source=req.source.zip(art.source_radius_m).and_then(|(read,radius)|{
            if !read.point_body.is_finite()||!read.emission.is_finite()||!(0. ..=1.).contains(&read.emission){return None;}
            let play=world.get_resource::<NativeSessionPlay>()?;let view=world.get_resource::<WorldView>()?;
            let dir=read.point_body.try_normalize()?;let ground=view.terrain.sample(dir)?;
            if ground.water!=terrain::WaterKind::Dry{return None;}
            let snow=f64::from(play.bridge.surface()?.frost_at(dir)?)/255.*SNOW_M;
            let plane=frame.body_to_local(dir*(ground.ground_radius_m+snow)).as_vec3();
            let s=Sphere::new(frame.body_to_local(read.point_body).as_vec3(),radius,plane,frame.vector_to_local(ground.normal).as_vec3())?;
            current(s).then_some(s)
        });
        let contact=req.contact.and_then(|read|{
            let c=read.actual;if !c.point_body.is_finite()||c.serial==0{return None;}
            let n=c.normal_body.try_normalize()?;
            let point=frame.body_to_local(c.point_body).as_vec3();let normal=frame.vector_to_local(n).as_vec3().try_normalize()?;
            let center=frame.body_to_local(c.point_body+n*art.contact_offset_m).as_vec3();
            let s=match read.receiver{
                EffectLightReceiver::Ground=>Sphere::new(center,art.contact_radius_m,point,normal)?,
                EffectLightReceiver::Object(object)=>{
                    if !object.current(world,frame){return None;}
                    let object=object.for_stroke_plane(point,normal)?;
                    if (center-point).dot(normal)<=RECEIVER_TOL_M{return None;}
                    Sphere{center,radius:art.contact_radius_m+BOUND_MARGIN_M,receiver:None,object:Some(object)}
                },
            };
            current(s).then_some(s)
        });
        let open=self.prove_paint_spheres(world,frame,[source,contact]);
        HeatObservation::from_visible_effect(req.owner,generation,frame,req.tool,
            req.source.filter(|_|open[0]),req.contact.filter(|_|open[1]).map(|c|c.actual))
    }
    fn prove_paint_spheres(&mut self,world:&mut World,frame:LocalFrame,spheres:[Option<Sphere>;2])->[bool;2]{
        let mut open=solid_clearance(world,spheres);
        let mut build_budget=MAX_TERRAIN_TRIANGLES;let mut inspect_budget=MAX_TERRAIN_TRIANGLES;
        for(i,s)in spheres.into_iter().enumerate(){if open[i]{open[i]=s.is_some_and(|s|self.terrain_clearance(world,frame,s,&mut build_budget,&mut inspect_budget));}}
        open
    }
    fn terrain_clearance(&mut self,world:&World,frame:LocalFrame,s:Sphere,build:&mut usize,inspect:&mut usize)->bool {
        self.terrain_clearance_policy(world,frame,s,build,inspect,false,false)
    }
    fn terrain_clearance_policy(&mut self,world:&World,frame:LocalFrame,s:Sphere,build:&mut usize,inspect:&mut usize,optical_pending:bool,report:bool)->bool {
        macro_rules! fail {($why:literal)=>{{if report{println!("E353_FX_TERRAIN reject={} center={:?} radius={}",$why,s.center,s.radius);}return false;}};}
        let Some(parts)=terrain_parts_policy(world,frame,s,optical_pending) else{fail!("parts_or_seam");};
        let meshes=world.resource::<Assets<Mesh>>();
        for entity in parts.into_iter().flatten(){
            let Some(handle)=world.get::<Mesh3d>(entity) else{fail!("missing_actual_mesh_or_transform");};
            let Some(mesh)=meshes.get(&handle.0) else{fail!("missing_actual_mesh_or_transform");};
            let Some(affine)=current_transform(world,entity) else{fail!("missing_actual_mesh_or_transform");};
            let Some(cache)=self.terrain_mesh(mesh,handle.0.id(),build) else{fail!("missing_actual_mesh_or_transform");};
            for block in &cache.blocks {
                let Some(bound)=block.bound.transformed(affine) else{fail!("missing_actual_mesh_or_transform");};
                if !s.overlaps_ground_bound(bound){continue;}
                if block.triangles.len()>*inspect{fail!("inspect_budget");}*inspect-=block.triangles.len();
                for t in &block.triangles {
                    let points=t.map(|p|affine.transform_point3(p));
                    let Some(b)=Box3::points(points)else{fail!("missing_actual_mesh_or_transform");};
                    // Only the pre-existing proven receiver permits the
                    // plane exemption. Neutral cloud uses the full enclosing
                    // triangle AABB (conservative), even behind any aim plane.
                    if s.overlaps_ground_triangle(b,points){fail!("actual_terrain_triangle");}
                }
            }
        }
        true
    }
}
fn butterfly_scene_current(world:&World,r:flower_pollen::ButterflyRequest,w:&global_weather::ForestWeatherFrame,s:Sphere)->bool{
    let Some(pilot)=world.get_resource::<Pilot>()else{return false;};
    let Some(play)=world.get_resource::<NativeSessionPlay>()else{return false;};
    let Some(view)=world.get_resource::<WorldView>()else{return false;};
    let Some(decor)=world.get_resource::<GlobalDecorBridge>()else{return false;};
    let Some(stream)=world.get_resource::<GlobalStreamRender>()else{return false;};
    let Some(visuals)=world.get_resource::<NativeObjectVisuals>()else{return false;};
    let Some(frost)=play.bridge.surface()else{return false;};
    let Some(marks)=play.bridge.confirmed_object_read()else{return false;};
    let Some(time)=play.bridge.confirmed_world_time()else{return false;};
    let Ok(hud)=play.controls.hud(&play.bridge)else{return false;};
    let Some(body)=hud.confirmed_local_pose else{return false;};
    let foot=DVec3::from_array(body.foot_body);
    let Some(foot_dir)=foot.try_normalize()else{return false;};
    let Some(radial)=r.live.body_point.try_normalize()else{return false;};
    let Some(dir)=r.center_body.try_normalize()else{return false;};
    // Authenticated current *own* Guest pose; no V11/V13 tool lane and
    // no guessed local render/predicted or remote other-body position.
    let own_current=match play.bridge.role(){
        SessionRole::Guest=>play.bridge.guest_session().is_some()&&hud.guest_session==play.bridge.guest_session()
            &&play.guest_camera_frame==Some(r.frame)&&play.bridge.confirmed_guest_body_pose()==Some(&body),
        SessionRole::Solo|SessionRole::Host=>true,
    };
    if !own_current||!body.grounded||native_swim::occupied_hands(world,&body)||DVec3::from_array(body.camera_origin)!=r.observer
        ||pilot.frame!=r.frame||stream.frame()!=r.frame||!stream.observers_ready()||view.center!=Some(pilot.dir)
        ||play.shop||play.fatal_visual||!play.history_ready||!play.snow_ready||play.bridge.fault().is_some()
        ||play.object_scene_frame!=Some(r.frame)||play.object_stamp!=Some(r.stamp)||marks.presentation_stamp()!=Some(r.stamp)
        ||play.bridge.guest_session()!=play.object_guest_session||play.bridge.profile().identity().seed!=r.seed
        ||!world.contains_resource::<Assets<Mesh>>()
        ||world.get_resource::<Time>().is_none_or(|t|t.elapsed_secs_f64().to_bits()!=r.sampled_at_s.to_bits())
        ||world.get_resource::<cozy_menu::FieldState>().is_none_or(|book|!book.is_hidden()||book.quiet)
        ||world.get_resource::<native_interface::NativeMapFrame>().is_none_or(|m|m.blocks_input())
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
        ||world.get_resource::<NativeVisualRig>().is_none_or(|rig|rig.options.quality!=CozyQuality::High)
        ||world.get_resource::<global_weather::sky::SkyPresentation>().is_none_or(|sky|!sky.enabled||sky.reduced_motion
            ||!sky.input.sun_elevation_deg.is_finite()||sky.input.sun_elevation_deg<10.)
        ||time.phase_tick!=w.shared.tick||w.visual_time_s.to_bits()!=r.visual_time_s.to_bits()
        ||w.hud.confirmed_cover!=Some(0.)
        ||!matches!(view.support.weather_support_site(r.observer),preview_world_support::WeatherSupportSite::Exterior)
        ||!matches!(view.support.weather_support_site(r.center_body),preview_world_support::WeatherSupportSite::Exterior)
        ||[w.shared.storm,w.shared.snow,w.shared.ice_rain,w.shared.fog].iter().any(|v|!v.is_finite())
        ||w.shared.storm>0.05||w.shared.snow>0.02||w.shared.ice_rain>0.01||w.shared.fog>0.35
        ||!w.nature_wind_body_mps.is_finite()||w.nature_wind_body_mps.length()>3.5
        ||!r.center_body.is_finite()||r.center_body.distance_squared(r.live.body_point+radial*0.37)>1e-14
        ||!r.observer.is_finite()||r.live.body_point.distance(r.observer)>=8.
        ||view.terrain.sample(foot_dir).is_none_or(|g|g.water!=terrain::WaterKind::Dry)
        ||view.terrain.sample(dir).is_none_or(|g|g.water!=terrain::WaterKind::Dry)
        ||frost.frost_at(dir)!=Some(0)||frost.frost_at(radial)!=Some(0)
        ||(play.normal_tree_tag.is_some()&&!normal_foot_is_current(play,pilot,stream,Some(decor),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>())){
        return false;
    }
    let g=r.geometry;
    // The exact accepted original source, not a decor ID-shaped guess.
    // The source scan ran immediately before these resource scopes returned;
    // revalidate actual mesh identity, live transform, cap and rest marking.
    if g.surface!=ObjectSurface::VegetationSource||r.live.id!=g.id||r.rest.id!=g.id
        ||r.live.surface!=g.surface||r.rest.surface!=g.surface||marks.scalar_at(&r.rest)!=Some(0)
        ||global_object_frost::active_geometry(world,g.mesh).ok()!=Some(g)
        ||world.get::<Mesh3d>(g.mesh).is_none_or(|m|m.0.id()!=r.mesh)
        ||current_transform(world,g.mesh).is_none()
        ||global_object_frost::object_site_at_mesh_point(world,g.mesh,r.frame,r.mesh_point).ok()!=Some(r.live)
        ||!decor.decor().presence(g.id).is_some_and(|p|p.visible==Some(g.lod)&&p.active_main==Some(g.scene)&&p.root==g.root)
        ||!visuals.caps.original_foliage_clear(world,g.id,g.scene,r.frame,r.stamp)
        ||!visuals.buildings.original_ice_clear(world,g.id,g.scene,r.frame,r.stamp){
        return false;
    }
    // Same exact local resident margin as the existing neutral proof. The
    // whole sphere needs real currently applied terrain and decorated area.
    let reach=f64::from(s.center.length()+s.radius)+16.;
    reach.is_finite()&&decor.local_ready_current(world,pilot.dir,r.frame,reach)
}
/// Revalidate the actual current own foot, weather, exact original crown
/// and same frost/mark/decor frontiers after the resource scopes return. This
/// is deliberately stricter than simply accepting a released forest value
/// or a tree-shaped decorator ID as a neutral visual permission.
fn crown_bird_scene_current(world:&World,r:native_bird::CrownBirdRequest,w:&global_weather::ForestWeatherFrame,s:Sphere)->bool{
    let Some(pilot)=world.get_resource::<Pilot>()else{return false;};
    let Some(play)=world.get_resource::<NativeSessionPlay>()else{return false;};
    let Some(view)=world.get_resource::<WorldView>()else{return false;};
    let Some(decor)=world.get_resource::<GlobalDecorBridge>()else{return false;};
    let Some(stream)=world.get_resource::<GlobalStreamRender>()else{return false;};
    let Some(visuals)=world.get_resource::<NativeObjectVisuals>()else{return false;};
    let Some(frost)=play.bridge.surface()else{return false;};
    let Some(marks)=play.bridge.confirmed_object_read()else{return false;};
    let Some(time)=play.bridge.confirmed_world_time()else{return false;};
    let Some(source)=world.get_resource::<global_living_nature::ReleasedCrownRead>()else{return false;};
    let Ok(hud)=play.controls.hud(&play.bridge)else{return false;};
    let Some(body)=hud.confirmed_local_pose else{return false;};
    let foot=DVec3::from_array(body.foot_body);
    let Some(foot_dir)=foot.try_normalize()else{return false;};
    let Some(dir)=r.center_body.try_normalize()else{return false;};
    let own_current=match play.bridge.role(){
        SessionRole::Guest=>play.bridge.guest_session().is_some()&&hud.guest_session==play.bridge.guest_session()
            &&play.guest_camera_frame==Some(r.frame)&&play.bridge.confirmed_guest_body_pose()==Some(&body),
        SessionRole::Solo|SessionRole::Host=>true,
    };
    if !own_current||!body.grounded||body.crouched||native_swim::occupied_hands(world,&body)||DVec3::from_array(body.camera_origin)!=r.observer
        ||pilot.frame!=r.frame||stream.frame()!=r.frame||!stream.observers_ready()||view.center!=Some(pilot.dir)
        ||play.shop||play.fatal_visual||!play.history_ready||!play.snow_ready||play.bridge.fault().is_some()
        ||play.bridge.station_solo_pending()||play.bridge.station_solo_seated()
        ||play.object_scene_frame!=Some(r.frame)||play.object_stamp!=Some(r.stamp)||marks.presentation_stamp()!=Some(r.stamp)
        ||play.bridge.guest_session()!=play.object_guest_session||play.bridge.profile().identity().seed!=r.seed
        ||!world.contains_resource::<Assets<Mesh>>()
        ||world.get_resource::<Time>().is_none_or(|t|t.elapsed_secs_f64().to_bits()!=r.sampled_at_s.to_bits())
        ||world.get_resource::<cozy_menu::FieldState>().is_none_or(|book|!book.is_hidden()||book.quiet)
        ||world.get_resource::<native_interface::NativeMapFrame>().is_none_or(|m|m.blocks_input())
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
        ||world.get_resource::<NativeVisualRig>().is_none_or(|rig|rig.options.quality!=CozyQuality::High)
        ||world.get_resource::<global_weather::sky::SkyPresentation>().is_none_or(|sky|!sky.enabled||sky.reduced_motion
            ||!sky.input.sun_elevation_deg.is_finite()||sky.input.sun_elevation_deg<10.)
        ||time.phase_tick!=w.shared.tick||w.visual_time_s.to_bits()!=r.visual_time_s.to_bits()
        ||w.hud.confirmed_cover!=Some(0.)
        ||!matches!(view.support.weather_support_site(r.observer),preview_world_support::WeatherSupportSite::Exterior)
        ||!matches!(view.support.weather_support_site(r.center_body),preview_world_support::WeatherSupportSite::Exterior)
        ||[w.shared.storm,w.shared.snow,w.shared.ice_rain,w.shared.fog].iter().any(|v|!v.is_finite())
        ||w.shared.storm>0.05||w.shared.snow>0.02||w.shared.ice_rain>0.01||w.shared.fog>0.35
        ||!w.nature_wind_body_mps.is_finite()||w.nature_wind_body_mps.length()>3.5
        ||!r.center_body.is_finite()||!r.observer.is_finite()||!r.crown_top_body.is_finite()
        ||!r.ground_direction.is_finite()||!r.ground_direction.is_normalized()
        ||r.center_body.distance_squared(r.crown_top_body+r.ground_direction*0.37)>1e-14
        ||r.crown_top_body.distance(r.observer)>20.
        ||view.terrain.sample(foot_dir).is_none_or(|g|g.water!=terrain::WaterKind::Dry)
        ||view.terrain.sample(dir).is_none_or(|g|g.water!=terrain::WaterKind::Dry)
        ||frost.frost_at(dir)!=Some(0)||frost.frost_at(r.ground_direction)!=Some(0)
        ||(play.normal_tree_tag.is_some()&&!normal_foot_is_current(play,pilot,stream,Some(decor),
            world.get_resource::<VerifiedOwnerTreeBank>(),world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>())){
        return false;
    }
    // Same exact current original split geometry that supplied the bounded
    // crown AABB support. Source-specific actual original cap AND icicle
    // completion is required; no missing attachment interpreted as dry.
    if !r.matches_read(source)||!source.current(world)||!matches!(r.id,global_decor_stream::DecorId::Vegetation(_))
        ||!decor.decor().presence(r.id).is_some_and(|p|p.visible==Some(r.lod)&&p.active_main==Some(r.scene)&&p.root==r.root)
        ||!visuals.caps.original_foliage_clear(world,r.id,r.scene,r.frame,r.stamp)
        ||!visuals.buildings.original_ice_clear(world,r.id,r.scene,r.frame,r.stamp)
        ||!visuals.icicles.original_foliage_clear(world,r.id,r.scene,r.frame,r.stamp)
        ||current_transform(world,r.root).is_none(){return false;}
    // The existing original DecorBodyPose comes from the actual semantic
    // tree ground anchor, not an arbitrary upward/world-space point.
    let Some(pose)=world.get::<DecorBodyPose>(r.root)else{return false;};
    let Some(ground)=view.terrain.sample(r.ground_direction)else{return false;};
    if ground.water!=terrain::WaterKind::Dry||!pose.origin.is_finite()||!pose.y.is_finite()
        ||pose.origin.distance(ground.ground_position())>1e-6||pose.y.distance_squared(r.ground_direction)>1e-12{return false;}
    // Require the whole actual local current decorated and terrain margin,
    // not a claim that a crown can exempt itself from the neutral sphere.
    let reach=f64::from(s.center.length()+s.radius)+16.;
    reach.is_finite()&&decor.local_ready_current(world,pilot.dir,r.frame,reach)
}
fn neutral_scene_current(world:&World,frame:LocalFrame,s:Sphere)->bool{remote_scene_current(world,frame,s,false)}
fn remote_tool_scene_current(world:&World,frame:LocalFrame,s:Sphere)->bool{remote_scene_current(world,frame,s,true)}
fn remote_scene_current(world:&World,frame:LocalFrame,s:Sphere,held_tools:bool)->bool{
    let Some(p)=world.get_resource::<Pilot>()else{return false;};
    let Some(play)=world.get_resource::<NativeSessionPlay>()else{return false;};
    let Some(view)=world.get_resource::<WorldView>()else{return false;};
    let Some(bridge)=world.get_resource::<GlobalDecorBridge>()else{return false;};
    let Some(stream)=world.get_resource::<GlobalStreamRender>()else{return false;};
    let Some(frost)=play.bridge.surface()else{return false;};
    let Some(dir)=frame.local_to_body(s.center.as_dvec3()).try_normalize()else{return false;};
    let receiver_ready=match play.bridge.role(){
        SessionRole::Host=>true,
        SessionRole::Guest=>{
            // V11 alone still owns Hauch. The V13 held-tool proof needs its
            // own actual current authenticated Host selection/pose; a V11
            // subscription does not grant another tool, nor vice versa.
            let capable=if held_tools{play.bridge.remote_host_tool_stamp().is_some_and(|(b,s)|
                play.controls.remote_host_display_tool(&play.bridge,b,s).is_some())}
                else{play.bridge.remote_host_breath_v11_status()==(true,true,false)};
            capable&&play.guest_camera_frame==Some(frame)&&play.bridge.confirmed_guest_body_pose().is_some()
        },
        SessionRole::Solo=>false,
    };
    if p.frame!=frame||stream.frame()!=frame||!stream.observers_ready()||view.center!=Some(p.dir)
        ||!receiver_ready||play.shop||play.fatal_visual||!play.history_ready||!play.snow_ready
        ||play.bridge.fault().is_some()||play.object_scene_frame!=Some(frame)||play.object_stamp.is_none()
        ||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=play.object_stamp
        ||play.bridge.guest_session()!=play.object_guest_session||!world.contains_resource::<Assets<Mesh>>()
        ||view.terrain.sample(dir).is_none_or(|g|g.water!=terrain::WaterKind::Dry)||frost.frost_at(dir).is_none(){return false;}
    let reach=f64::from(s.center.length()+s.radius)+16.;
    reach.is_finite()&&bridge.local_ready_current(world,p.dir,frame,reach)
}
fn remote_effect_actor_current(world:&World,scope:RemoteLightScope)->bool{
    let Some(play)=world.get_resource::<NativeSessionPlay>()else{return false;};
    if play.bridge.source_sequence()!=Some(scope.source)||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=Some(scope.marks)
        ||play.object_stamp!=Some(scope.marks)||play.bridge.network_world()!=Some(scope.binding.world)
        ||play.bridge.guest_session()!=Some(scope.binding.session)||scope.binding.peer!=preview_coop::GUEST_PEER{return false;}
    match(scope.actor,play.bridge.role()){
        (RemoteLightActor::Guest(eq),SessionRole::Host)=>play.bridge.host_guest_equipment(scope.binding)==Some(eq)
            &&play.bridge.economy().is_some_and(|e|e.is_owned(usize::from(eq.index))&&e.tools().get(usize::from(eq.index)).is_some_and(|t|t.supported)),
        (RemoteLightActor::Host{host_session,equipped},SessionRole::Guest)=>play.bridge.remote_host_tool_stamp().is_some_and(|(binding,stamp)|
            binding==scope.binding&&stamp.host_session==host_session&&stamp.equipment()==Some(equipped)
                &&play.controls.remote_host_display_tool(&play.bridge,binding,stamp).is_some()),
        _=>false,
    }
}
fn remote_effect_original_current(world:&World,scope:RemoteLightScope)->bool{
    if !remote_effect_actor_current(world,scope){return false;}
    let Some(play)=world.get_resource::<NativeSessionPlay>()else{return false;};
    let held=match(scope.actor,play.bridge.role()){
        (RemoteLightActor::Guest(eq),SessionRole::Host) if play.bridge.host_guest_equipment(scope.binding)==Some(eq)=>
            remote_player::original_tool_outlets(world,scope.binding,eq),
        (RemoteLightActor::Host{host_session,equipped},SessionRole::Guest) if play.bridge.remote_host_tool_stamp().is_some_and(|(binding,stamp)|
            binding==scope.binding&&stamp.host_session==host_session&&stamp.equipment()==Some(equipped)
                &&play.controls.remote_host_display_tool(&play.bridge,binding,stamp).is_some())=>
            remote_player::original_remote_host_tool_outlets(world,scope.binding,host_session,equipped),
        _=>None,
    };
    held.is_some_and(|h|h.frame==scope.frame&&h.outlets[0].is_some_and(|o|o.point==scope.primary_tip))
}
fn remote_effect_scene_current(world:&World,scope:RemoteLightScope,s:Sphere)->bool{
    remote_effect_actor_current(world,scope)&&remote_tool_scene_current(world,scope.frame,s)
}
fn local_configured_scene_current(world:&World,scope:LocalConfiguredPaintScope,s:Sphere)->bool{
    let Some(p)=world.get_resource::<Pilot>()else{return false;};
    let Some(play)=world.get_resource::<NativeSessionPlay>()else{return false;};
    let Some(view)=world.get_resource::<WorldView>()else{return false;};
    let Some(decor)=world.get_resource::<GlobalDecorBridge>()else{return false;};
    let Some(stream)=world.get_resource::<GlobalStreamRender>()else{return false;};
    let Some(frost)=play.bridge.surface()else{return false;};
    let Some(dir)=scope.frame.local_to_body(s.center.as_dvec3()).try_normalize()else{return false;};
    let Some(id)=transport::EQUIPMENT_IDS.get(scope.index).copied().filter(|_|scope.index>=transport::DIRECT_COUNT)else{return false;};
    let tool=match (scope.guest,play.bridge.role()){
        (None,SessionRole::Solo|SessionRole::Host) if play.bridge.extended_world_identity()==Some(scope.world)=>
            play.bridge.economy().filter(|e|e.selected_index()==scope.index).map(|e|e.selected()),
        (Some((binding,eq)),SessionRole::Guest) if binding.peer==preview_coop::GUEST_PEER&&binding.world==scope.world
            &&play.bridge.network_world()==Some(binding.world)&&play.bridge.guest_session()==Some(binding.session)
            &&play.bridge.guest_equipment_v10_status().1&&play.bridge.guest_equipment_pending().is_none()
            &&play.guest_camera_frame==Some(scope.frame)&&play.bridge.confirmed_guest_body_pose().is_some()=>
            play.controls.guest_equipped_tool(&play.bridge).filter(|(current,_,_)|*current==eq&&usize::from(eq.index)==scope.index).map(|(_,tool,_)|tool),
        _=>None,
    };
    if tool.is_none_or(|t|!t.supported||t.id!=id||!matches!(&t.effect,preview_economy::ForestHeatEffect::Configured(_)))
        ||!play.bridge.configured_heat_capability()||play.bridge.source_sequence()!=Some(scope.source)
        ||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=Some(scope.marks)||play.object_stamp!=Some(scope.marks)
        ||play.object_scene_frame!=Some(scope.frame)||play.bridge.guest_session()!=play.object_guest_session
        ||p.frame!=scope.frame||stream.frame()!=scope.frame||!stream.observers_ready()||view.center!=Some(p.dir)
        ||play.shop||play.fatal_visual||!play.history_ready||!play.snow_ready||play.bridge.fault().is_some()
        ||world.get_resource::<cozy_menu::FieldState>().is_some_and(|v|!v.is_hidden())
        ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
        ||world.get_resource::<MountedToolRead>().is_none_or(|r|r.id!=Some(id)||r.frame!=Some(scope.frame))
        ||global_tool_presentation::actual_mounted_root(world,id).is_none()||!world.contains_resource::<Assets<Mesh>>()
        ||view.terrain.sample(dir).is_none_or(|g|g.water!=terrain::WaterKind::Dry)||frost.frost_at(dir).is_none(){return false;}
    let reach=f64::from(s.center.length()+s.radius)+16.;
    reach.is_finite()&&decor.local_ready_current(world,p.dir,scope.frame,reach)
}
fn local_direct_scene_current(world:&World,scope:LocalDirectPaintScope,s:Sphere)->bool{
    local_direct_scene_current_policy(world,scope,s,false)
}
fn local_direct_scene_current_policy(world:&World,scope:LocalDirectPaintScope,s:Sphere,optical_pending:bool)->bool{
    let Some(p)=world.get_resource::<Pilot>()else{return false;};
    let Some(play)=world.get_resource::<NativeSessionPlay>()else{return false;};
    let Some(view)=world.get_resource::<WorldView>()else{return false;};
    let Some(decor)=world.get_resource::<GlobalDecorBridge>()else{return false;};
    let Some(stream)=world.get_resource::<GlobalStreamRender>()else{return false;};
    let Some(frost)=play.bridge.surface()else{return false;};
    let Some(dir)=scope.frame.local_to_body(s.center.as_dvec3()).try_normalize()else{return false;};
    let Some(id)=transport::EQUIPMENT_IDS.get(scope.index).copied().filter(|_|scope.index<transport::DIRECT_COUNT)else{return false;};
    if play.bridge.role()!=scope.role{return false;}
    let tool=match (scope.guest,scope.role){
        (None,SessionRole::Solo) if play.bridge.extended_world_identity()==scope.world=>
            play.bridge.economy().filter(|e|e.selected_index()==scope.index).map(|e|e.selected()),
        (None,SessionRole::Host) if scope.world.is_some()&&play.bridge.network_world()==scope.world=>
            play.bridge.economy().filter(|e|e.selected_index()==scope.index).map(|e|e.selected()),
        (Some((binding,eq)),SessionRole::Guest) if binding.peer==preview_coop::GUEST_PEER&&Some(binding.world)==scope.world
            &&play.bridge.network_world()==Some(binding.world)&&play.bridge.guest_session()==Some(binding.session)
            &&play.guest_camera_frame==Some(scope.frame)&&play.bridge.confirmed_guest_body_pose().is_some()=>match eq{
                Some(eq) if play.bridge.guest_equipment_v9_status().1&&play.bridge.guest_equipment_pending().is_none()=>
                    play.controls.guest_equipped_tool(&play.bridge).filter(|(current,_,_)|*current==eq&&usize::from(eq.index)==scope.index).map(|(_,tool,_)|tool),
                None if scope.index==0&&play.bridge.guest_action_v8_status().1=>play.controls.guest_idle_tool(&play.bridge),
                _=>None,
            },
        _=>None,
    };
    if tool.is_none_or(|t|!t.supported||t.id!=id||!matches!(&t.effect,preview_economy::ForestHeatEffect::Direct))
        ||play.bridge.source_sequence()!=Some(scope.source)||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=Some(scope.marks)
        ||play.object_stamp!=Some(scope.marks)||play.object_scene_frame!=Some(scope.frame)||play.bridge.guest_session()!=play.object_guest_session
        ||p.frame!=scope.frame||stream.frame()!=scope.frame||!stream.observers_ready()||view.center!=Some(p.dir)
        ||play.shop||play.fatal_visual||!play.history_ready||(!play.snow_ready&&!optical_pending)||play.bridge.fault().is_some()
        ||world.get_resource::<cozy_menu::FieldState>().is_some_and(|v|!v.is_hidden())
        ||world.get_resource::<native_interface::NativeMapFrame>().is_some_and(|m|m.blocks_input())
        ||world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
        ||world.get_resource::<MountedToolRead>().is_none_or(|r|r.id!=Some(id)||r.frame!=Some(scope.frame)||r.outlet_local.is_none())
        // Hauch uses the real mount owner's existing authored lower-visor
        // outlet (no physical held tool root). All physical tools prove it.
        ||scope.index!=0&&global_tool_presentation::actual_mounted_root(world,id).is_none()||!world.contains_resource::<Assets<Mesh>>()
        ||view.terrain.sample(dir).is_none_or(|g|g.water!=terrain::WaterKind::Dry)||frost.frost_at(dir).is_none(){return false;}
    let reach=f64::from(s.center.length()+s.radius)+16.;
    reach.is_finite()&&decor.local_ready_current(world,p.dir,scope.frame,reach)
}
fn scene_spheres(world:&World,frame:LocalFrame,prepared:&ToolSubmission,mounted:MountedToolRead,direct_ground:bool,guest_direct_current:bool,
    vol:global_heat_lighting::HeatOpenVolume)->Option<(Option<Sphere>,Option<Sphere>)>{
    let p=world.get_resource::<Pilot>()?;let play=world.get_resource::<NativeSessionPlay>()?;
    let view=world.get_resource::<WorldView>()?;let bridge=world.get_resource::<GlobalDecorBridge>()?;
    let frost=play.bridge.surface()?;
    if p.frame!=frame||view.center!=Some(p.dir)||(play.bridge.role()==SessionRole::Guest&&!guest_direct_current)||play.shop||play.fatal_visual
        ||!play.history_ready||!play.snow_ready||play.bridge.fault().is_some()||play.object_scene_frame!=Some(frame)
        ||play.object_stamp.is_none()||play.bridge.confirmed_object_read().and_then(|m|m.presentation_stamp())!=play.object_stamp
        ||play.bridge.guest_session()!=play.object_guest_session{return None;}
    let sample=&prepared.sample;
    let source=if let Some((r,outlet))=vol.source_radius_m.zip(mounted.outlet_local).filter(|(_,o)|mounted.opacity>0.&&o.distance_squared(sample.eye.translation)<=16.) {
        let body=frame.local_to_body(outlet.as_dvec3());let dir=body.try_normalize()?;
        let ground=view.terrain.sample(dir)?;
        let snow=f64::from(frost.frost_at(dir)?)/255.*SNOW_M;
        let receiver=frame.body_to_local(dir*(ground.ground_radius_m+snow)).as_vec3();
        if ground.water==terrain::WaterKind::Lake{None}else{Sphere::new(outlet,r,receiver,frame.vector_to_local(ground.normal).as_vec3())}
    }else{None};
    let contact=if direct_ground {
        match (sample.aim,prepared.surface){
            (global_tool_presentation::Aim::Contact(aim),Some((point,normal))) if aim.distance_squared(point)<=0.002*0.002=>{
                let n=normal.try_normalize()?;let n=if n.dot(point-sample.eye.translation)>0.{-n}else{n};
                Sphere::new(point+n*(vol.contact_offset_m as f32),vol.contact_radius_m,point,n)
            }
            _=>None,
        }
    }else{None};
    let distance=[source,contact].into_iter().flatten().map(|s|f64::from(s.center.length()+s.radius)).fold(0.,f64::max);
    // Same authored local coverage margin as native_decor_tick. No proof
    // against a partial/old decor selection even if a single mesh looks clear.
    if !bridge.local_ready_current(world,p.dir,frame,distance+16.){return None;}
    Some((source,contact))
}
/// Exact radial cell half-spaces. If a lamp overlaps a chunk seam, a missing
/// water/earth/snow neighbor could occlude it: decline this conservative first
/// route rather than sampling a few guessed terrain rays.
fn terrain_parts_policy(world:&World,frame:LocalFrame,s:Sphere,optical_pending:bool)->Option<[Option<Entity>;2]>{
    let body=frame.local_to_body(s.center.as_dvec3());let dir=body.try_normalize()?;
    let stream=world.get_resource::<GlobalStreamRender>()?;let grid=stream.state().grid();
    let id=grid.cell_for(dir)?;let bounds=grid.bounds(id)?;
    for i in 0..4 {
        let mut n=bounds.corners[i].cross(bounds.corners[(i+1)%4]).try_normalize()?;
        if n.dot(bounds.center)<0.{n=-n;}
        if body.dot(n)<=f64::from(s.radius){return None;}
    }
    if stream.frame()!=frame||!stream.visible_earth_at(world,dir){return None;}
    let (earth,water)=stream.active_entities(id)?;if water.is_some(){return None;}
    let request=stream.active_request(id)?;
    let play=world.get_resource::<NativeSessionPlay>()?;if play.pending.contains(&id)&&!optical_pending{return None;}
    let snow=world.get_resource::<GlobeSnow>()?.resident.get(&id)?;
    if snow.request!=request||snow.parent!=earth{return None;}
    let snow_entity=if let Some((entity,handle))=&snow.part {
        if world.get::<Mesh3d>(*entity)?.0!=*handle||world.get::<ChildOf>(*entity)?.parent()!=earth
            ||!world.get::<InheritedVisibility>(*entity)?.get(){return None;}
        Some(*entity)
    }else{None};
    Some([Some(earth),snow_entity])
}
fn actual_ancestor_visibility(world:&World,mut e:Entity)->Option<bool>{
    for _ in 0..MAX_PARENT_DEPTH {
        match world.get::<Visibility>(e).copied(){Some(Visibility::Hidden)=>return Some(false),Some(Visibility::Visible)=>return Some(true),_=>{}}
        let Some(parent)=world.get::<ChildOf>(e) else{return Some(true);};e=parent.parent();
    }None
}
fn actual_transform(world:&World,mut e:Entity)->Option<Affine3A>{
    let mut a=Affine3A::IDENTITY;
    for _ in 0..MAX_PARENT_DEPTH {
        let t=world.get::<Transform>(e)?.compute_affine();if !t.is_finite(){return None;}
        a=t*a;
        let Some(parent)=world.get::<ChildOf>(e) else{return a.is_finite().then_some(a);};e=parent.parent();
    }None
}
fn current_transform(world:&World,e:Entity)->Option<Affine3A>{
    let actual=actual_transform(world,e)?;let propagated=world.get::<GlobalTransform>(e)?.affine();
    if !propagated.is_finite(){return None;}
    // This immutable terrain receiver must be the same actually rendered
    // transform. Unknown/stale parent propagation declines the proof.
    [Vec3::ZERO,Vec3::X,Vec3::Y,Vec3::Z].into_iter().all(|p|propagated.transform_point3(p).distance_squared(actual.transform_point3(p))<=1e-8).then_some(propagated)
}
fn solid_root(world:&World,mut e:Entity)->Option<bool>{
    for _ in 0..MAX_PARENT_DEPTH {
        if world.get::<SolidSceneRoot>(e).is_some()||world.get::<DecorScene>(e).is_some(){return Some(true);}
        let Some(parent)=world.get::<ChildOf>(e) else{return Some(false);};e=parent.parent();
    }None
}
/// A named root is not an exemption. Require the exact currently selected
/// authored scene and slot under this receiver's actual root. Other object
/// roots, detached caps, arbitrary descendants and pending LODs stay solid.
fn authored_receiver_part(world:&World,e:Entity,receiver:ObjectPaintReceiver)->bool{
    let g=receiver.geometry;
    if e==g.mesh{return true;}
    if world.get::<VegetationFrostAttachment>(e).is_some(){return false;}
    if let Ok(part)=global_object_frost::active_geometry(world,e){
        return part.id==g.id&&part.lod==g.lod&&part.root==g.root
            &&part.surface!=ObjectSurface::VegetationSnow&&part.scene==g.scene&&part.slot==g.slot;
    }
    // Building base primitives are not frost contacts. They may still be
    // the same actual authored shell's base, under the exact active base
    // slot (not a guessed opposite wall or a nearby decor object).
    if g.surface!=ObjectSurface::BuildingShell{return false;}
    let mut at=e;
    for _ in 0..MAX_PARENT_DEPTH{
        if world.get::<DecorIdentity>(at).is_some(){return false;}
        if let Some(scene)=world.get::<DecorScene>(at){
            if scene.id!=g.id||scene.lod!=g.lod||scene.frost{return false;}
            let Some(slot)=world.get::<ChildOf>(at).map(ChildOf::parent)else{return false;};
            return world.get::<DecorBaseSlot>(slot).is_some_and(|s|s.0==g.id)
                &&world.get::<ChildOf>(slot).is_some_and(|r|r.parent()==g.root)
                &&world.get::<DecorIdentity>(g.root).is_some_and(|id|id.0==g.id)
                &&world.get::<DecorCurrentLod>(g.root).is_some_and(|lod|lod.0==g.lod)
                &&world.get::<DecorBodyPose>(g.root).is_some()
                &&world.get::<DecorFrostSlot>(g.slot).is_some_and(|f|f.0==g.id);
        }
        let Some(parent)=world.get::<ChildOf>(at)else{return false;};at=parent.parent();
    }
    false
}
/// Only geometry of the exact owning receiver may be behind the impact
/// plane. A mixed cap batch is never a single-object proof. A face reaching
/// in front of that plane and overlapping our conservative sphere blocks it.
fn object_mesh_behind(world:&World,e:Entity,mesh:&Mesh,tree:Option<&TreeSurface>,s:Sphere,a:Box3,b:Box3,budget:&mut usize)->bool{
    let Some(receiver)=s.object else{return false;};
    if !authored_receiver_part(world,e,receiver)||actual_ancestor_visibility(world,e)!=Some(true)
        ||!world.get::<InheritedVisibility>(e).is_some_and(|v|v.get()){return false;}
    let Some(affine)=current_transform(world,e)else{return false;};
    if mesh.primitive_topology()!=PrimitiveTopology::TriangleList{return false;}
    let Ok(VertexAttributeValues::Float32x3(positions))=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)else{return false;};
    let Ok(indices)=mesh.try_indices_option()else{return false;};
    let len=indices.map_or(positions.len(),|i|i.len());
    if len==0||len%3!=0{return false;}
    let count=len/3;
    match tree{
        // Current global cap publication binds exactly one actual plant by
        // VegetationFrostAttachment and one None (mesh-tag) triangle range.
        Some(TreeSurface::Caps(ranges)) if e!=receiver.geometry.mesh||ranges.as_slice()!=[(count,None)]=>return false,
        Some(TreeSurface::Branch(token)) if *token!=e.to_bits()=>return false,
        _=>{},
    }
    let(p,n)=(receiver.point,receiver.normal);
    if a.max_plane(p,n)<=OBJECT_RECEIVER_TOL_M&&b.max_plane(p,n)<=OBJECT_RECEIVER_TOL_M{return true;}
    if count>*budget{return false;}*budget-=count;
    let mut indexed=indices.map(|i|i.iter());
    for t in 0..count{
        let points=(||->Option<[Vec3;3]>{
            let mut xyz=[Vec3::ZERO;3];
            for(j,out)in xyz.iter_mut().enumerate(){let i=match indexed.as_mut(){Some(i)=>i.next()?,None=>t*3+j};
                *out=affine.transform_point3(Vec3::from_array(*positions.get(i)?));}
            Some(xyz)
        })();
        let Some(points)=points else{return false;};let Some(bound)=Box3::points(points)else{return false;};
        if bound.overlaps(s)&&points.iter().any(|q|(*q-p).dot(n)>OBJECT_RECEIVER_TOL_M){return false;}
    }
    true
}
fn solid_clearance<const N:usize>(world:&mut World,spheres:[Option<Sphere>;N])->[bool;N]{
    macro_rules! fail {($why:literal)=>{{if N==12&&fx_proof_trace(){println!("E353_FX_SOLID reject={}",$why);}return [false;N];}};}
    let mut result=spheres.map(|s|s.is_some());if !result.iter().any(|x|*x){return result;}
    let mut query=world.query::<(Entity,&Mesh3d,Option<&GlobalTransform>,Option<&Aabb>,Option<&SceneContactTag>,Option<&TreeSurface>,Option<&InheritedVisibility>)>();
    let meshes=world.resource::<Assets<Mesh>>();let mut seen=0usize;let mut scanned=0usize;let mut fallback=MAX_FALLBACK_VERTICES;let mut object_budget=MAX_OBJECT_TRIANGLES;
    for (e,h,global,bounds,tag,tree,visibility) in query.iter(world){
        scanned+=1;if scanned>MAX_SCANNED_MESHES{fail!("scan_budget");}
        if tag==Some(&SceneContactTag::Ignore){continue;}
        if tag.is_none(){
            // Actual authored solid roots must never become holes while a
            // collider/LOD tag is being published. Other ephemeral view and
            // terrain meshes are not world solid roots.
            match solid_root(world,e){Some(false)=>continue,Some(true)=>{},None=>fail!("root_unknown")}
        }
        seen+=1;if seen>MAX_TAGGED_MESHES{fail!("tagged_budget");}
        if visibility.is_some_and(|v|!v.get())&&actual_ancestor_visibility(world,e)==Some(false){continue;}
        let Some(mesh)=meshes.get(&h.0)else{fail!("missing_mesh");};
        let authored_bound=tag==Some(&SceneContactTag::SolidBlocker)||tag.is_none()||tree.is_some()
            ||world.get::<global_object_frost::DeformedObjectMesh>(e).is_some();
        // Static authoring bounds, cap full-extrusion bounds and the building
        // deformation owner's freshly inserted current AABB are conservative.
        // Everything else must derive its actual current mesh bound within a
        // bounded work budget; a failure is never interpreted as open space.
        let aabb=if authored_bound&&bounds.is_some(){bounds.copied()}else{
            let Some(vertices)=checked_vertex_count(mesh)else{fail!("missing_cpu_mesh");};
            if vertices>fallback{fail!("fallback_vertex_budget");}fallback-=vertices;mesh.get_aabb()
        };
        let Some(bound)=aabb.and_then(Box3::from_aabb)else{fail!("bounds");};
        let Some(actual)=actual_transform(world,e)else{fail!("actual_transform");};
        let Some(global)=global.map(|g|g.affine()).filter(|g|g.is_finite())else{fail!("global_transform");};
        let (Some(a),Some(b))=(bound.transformed(actual),bound.transformed(global))else{fail!("transformed_bound");};
        // Includes both current hierarchy and actual propagated render bound
        // during post-scene changes. No trust in old world-space AABBs/cache.
        for(i,s)in spheres.into_iter().enumerate(){
            if !result[i]{continue;}let Some(s)=s else{continue;};
            if (a.overlaps(s)||b.overlaps(s))&&!object_mesh_behind(world,e,mesh,tree,s,a,b,&mut object_budget){if N==12&&fx_proof_trace(){println!("E353_FX_SOLID blocked_slot={i} entity={e:?} tag={tag:?}");}result[i]=false;}
        }
        if !result.iter().any(|x|*x){break;}
    }
    result
}

#[cfg(test)]
mod neutral_volume_source_tests {
    use super::*;
    #[test]
    fn neutral_prefix_is_current_and_cannot_reach_or_cross_receiver(){
        let start=Vec3::ZERO;let old=Vec3::X*12.;let fresh=Vec3::new(8.,1.,0.);let normal=-Vec3::X;
        let width=0.2;
        let(dir,len)=neutral_prefix_length(start,old,fresh,width,4.).unwrap();
        let end=start+dir*len;
        assert!(end.y>0.&&len<=4.&&len<start.distance(old));
        assert!((end-fresh).dot(normal)>width*3.4+BOUND_MARGIN_M);
        assert!(neutral_prefix_length(start,old,Vec3::X*0.05,width,4.).is_none());
    }
    #[test]
    fn neutral_never_uses_receiver_plane_exemption() {
        let center=Vec3::new(0.,0.08,0.);
        let points=[Vec3::new(-0.02,-0.01,0.),Vec3::new(0.02,-0.01,0.),Vec3::new(0.,-0.01,0.02)];
        let bound=Box3::points(points).unwrap();
        let old=Sphere::new(center,0.10,Vec3::ZERO,Vec3::Y).unwrap();
        let neutral=Sphere::neutral(center,0.10).unwrap();
        assert!(!old.overlaps_ground_bound(bound)&&!old.overlaps_ground_triangle(bound,points));
        assert!(neutral.overlaps_ground_bound(bound)&&neutral.overlaps_ground_triangle(bound,points));
        assert!(Sphere::neutral(center,0.31).is_none());
        assert!(Sphere::neutral(Vec3::splat(f32::NAN),0.10).is_none());
    }
}
