//! Optional bounded E256 *hidden* paired-terrain retirement.
//! The existing stream remains sole canonical Earth/edge/water owner.
//! The native Frost owner separately attests pristine old+new snow in the
//! current prepare tick and explicitly transfers one old shell.
//! This module never makes retired geometry visible or rebuilds a mesh.
use super::{ChunkParts,ChunkMeshRequest,ChunkId,ChunkLod,GlobalStreamChunkPart,StreamSurfaceLayer,SnowPairPermit};
use bevy::{asset::AssetId,camera::visibility::VisibilityRange,math::DVec3,prelude::*};
use std::collections::{BTreeMap,BTreeSet};

const MAX_ADMISSIONS:usize=4;
const MAX_RETIRED_TICKS:u64=120;
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct TerrainFadeSource{
    pub request:ChunkMeshRequest,
    pub earth:Entity,pub earth_mesh:Handle<Mesh>,
    pub shell:Entity,pub shell_mesh:Handle<Mesh>,
}
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct TerrainFadeAdmission{
    pub prior_tick:u64,pub old:TerrainFadeSource,pub new:TerrainFadeSource,
}
impl TerrainFadeAdmission{
    pub(crate) fn chunk(&self)->ChunkId{self.old.request.spec.id}
    fn valid(&self)->bool{
        let a=self.old.request;let b=self.new.request;
        let entities=[self.old.earth,self.new.earth,self.old.shell,self.new.shell];
        let meshes=[self.old.earth_mesh.id(),self.new.earth_mesh.id(),self.old.shell_mesh.id(),self.new.shell_mesh.id()];
        self.prior_tick>0&&a.spec.id==b.spec.id&&a.ticket.chunk==a.spec.id&&b.ticket.chunk==b.spec.id
            &&a.ticket.stream_epoch==b.ticket.stream_epoch&&a.spec.grid_side==b.spec.grid_side
            &&a.spec.edge_segments==b.spec.edge_segments
            &&matches!((a.spec.lod,b.spec.lod),(ChunkLod::Mid,ChunkLod::Far)|(ChunkLod::Far,ChunkLod::Mid))
            &&entities.into_iter().collect::<BTreeSet<_>>().len()==4
            &&meshes.into_iter().collect::<BTreeSet<_>>().len()==4
    }
}
/// Exact retired root's original owned mesh identities. Shell ownership is
/// updated by the native snow row transfer, never guessed at hidden retire.
#[derive(Component,Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) struct RetiredTerrainVisual{
    pub old_request:ChunkMeshRequest,pub new_request:ChunkMeshRequest,
    pub old_earth:Entity,pub old_shell:Entity,pub new_earth:Entity,pub new_shell:Entity,
    pub old_earth_mesh:AssetId<Mesh>,pub old_shell_mesh:AssetId<Mesh>,
    pub new_earth_mesh:AssetId<Mesh>,pub new_shell_mesh:AssetId<Mesh>,
    pub shell_claimed:bool,
}
impl RetiredTerrainVisual{
    fn same_source(self,other:Self)->bool{Self{shell_claimed:false,..self}==Self{shell_claimed:false,..other}}
}
/// Exact native presentation-owned ranges. Core can immediately restore
/// the canonical incoming meshes if the stream or Frost owner revokes a
/// pair before the late native presenter gets another tick.
#[derive(Component,Clone,PartialEq)]
pub(crate) struct TerrainFadeRangeLease{pub owner:RetiredTerrainVisual,pub range:VisibilityRange}
#[derive(Clone,Debug)]
pub(crate) struct RetiredTerrainPair{
    pub old:TerrainFadeSource,pub new:TerrainFadeSource,pub origin_body:DVec3,pub created_tick:u64,
    shell_claimed:bool,presented_tick:Option<u64>,
}
impl RetiredTerrainPair{
    pub(crate) fn marker(&self)->RetiredTerrainVisual{RetiredTerrainVisual{
        old_request:self.old.request,new_request:self.new.request,old_earth:self.old.earth,old_shell:self.old.shell,
        new_earth:self.new.earth,new_shell:self.new.shell,
        old_earth_mesh:self.old.earth_mesh.id(),old_shell_mesh:self.old.shell_mesh.id(),
        new_earth_mesh:self.new.earth_mesh.id(),new_shell_mesh:self.new.shell_mesh.id(),shell_claimed:self.shell_claimed}}
    pub(crate) fn shell_claimed(&self)->bool{self.shell_claimed}
}
#[derive(Default)]
pub(super) struct TerrainFadeQueue{
    prior:BTreeMap<ChunkId,TerrainFadeAdmission>,
    pristine:BTreeMap<ChunkId,TerrainFadeAdmission>,
    retired:Option<RetiredTerrainPair>,
}
impl TerrainFadeQueue{
    pub(super) fn replace_admissions(&mut self,current_tick:u64,rows:Vec<TerrainFadeAdmission>)->bool{
        self.prior.clear();self.pristine.clear();
        if self.retired.is_some(){return rows.is_empty();}
        if rows.len()>MAX_ADMISSIONS{return false;}
        let mut next=BTreeMap::new();
        for row in rows{
            if row.prior_tick!=current_tick||!row.valid()||next.insert(row.chunk(),row).is_some(){return false;}
        }
        self.prior=next;true
    }
    pub(super) fn admissions(&self,tick:u64)->Vec<TerrainFadeAdmission>{
        if self.retired.is_some(){return Vec::new();}
        self.prior.values().filter(|r|r.prior_tick.checked_add(1)==Some(tick)).cloned().collect()
    }
    /// The actual current native Frost prepare (after exact real old/new
    /// snow rows, current pristine lookup and dirty-receipt checks) confirms
    /// these exact prior admissions. Missing/unknown/oversized never grants.
    pub(super) fn submit_pristine(&mut self,tick:u64,rows:Vec<TerrainFadeAdmission>)->bool{
        self.pristine.clear();
        if rows.len()>MAX_ADMISSIONS||self.retired.is_some()&&!rows.is_empty(){return false;}
        let mut next=BTreeMap::new();
        for row in rows{
            if row.prior_tick.checked_add(1)!=Some(tick)||self.prior.get(&row.chunk())!=Some(&row)
                ||next.insert(row.chunk(),row).is_some(){return false;}
        }
        self.pristine=next;true
    }
    pub(super) fn clear_admissions(&mut self){self.prior.clear();self.pristine.clear();}
    pub(super) fn retired(&self)->Option<&RetiredTerrainPair>{self.retired.as_ref()}
    pub(super) fn claimed(&self)->Option<&RetiredTerrainPair>{self.retired.as_ref().filter(|p|p.shell_claimed)}
    pub(super) fn should_release(&self,tick:u64)->bool{
        self.retired.as_ref().is_some_and(|p|!p.shell_claimed||p.presented_tick.and_then(|t|t.checked_add(1))!=Some(tick)
            ||tick.checked_sub(p.created_tick).is_none_or(|age|age>MAX_RETIRED_TICKS))
    }
    pub(super) fn try_retire(&mut self,world:&mut World,old:&ChunkParts,new:&ChunkParts,permit:&SnowPairPermit,tick:u64)->bool{
        if self.retired.is_some()||old.water.is_some()||new.water.is_some()||old.origin_body!=new.origin_body||!old.origin_body.is_finite(){return false;}
        let Some(row)=self.pristine.get(&old.request.spec.id)else{return false;};
        if row.prior_tick.checked_add(1)!=Some(tick)||!row.valid()||row.old.request!=old.request||row.new.request!=new.request
            ||row.old.earth!=old.earth.entity||row.new.earth!=new.earth.entity||row.old.earth_mesh!=old.earth.mesh||row.new.earth_mesh!=new.earth.mesh
            ||permit.request!=row.new.request||permit.earth!=row.new.earth||permit.built_tick>=tick
            ||permit.shell.as_ref().is_none_or(|(e,m)|*e!=row.new.shell||*m!=row.new.shell_mesh)
            ||!source_actual(world,&row.old,false)||!source_actual(world,&row.new,true){return false;}
        // The same exact root origin / local shell identity grants identical
        // per-side dither on Earth AND snow later. No changed-edge group.
        if world.get::<Transform>(row.old.earth)!=world.get::<Transform>(row.new.earth){return false;}
        let pair=RetiredTerrainPair{old:row.old.clone(),new:row.new.clone(),origin_body:old.origin_body,
            created_tick:tick,shell_claimed:false,presented_tick:None};
        // Every old drawable is hidden *immediately*, even before normal
        // VisibilityPropagate. Strip the old canonical marker before any
        // possible subsequent query. Do not retain any Water/third child.
        world.entity_mut(row.old.earth).remove::<GlobalStreamChunkPart>()
            .insert((Visibility::Hidden,InheritedVisibility::HIDDEN,pair.marker()));
        world.entity_mut(row.old.shell).insert(InheritedVisibility::HIDDEN);
        self.retired=Some(pair);self.clear_admissions();true
    }
    /// Called only when the actual native snow resident row is replaced by
    /// its exact published next row. Return the updated root marker for the
    /// same native Commands boundary; caller MUST NOT drop the old shell.
    pub(super) fn claim_shell(&mut self,tick:u64,old_request:ChunkMeshRequest,old_earth:Entity,old_shell:&(Entity,Handle<Mesh>),
        new_request:ChunkMeshRequest,new_earth:Entity,new_shell:&(Entity,Handle<Mesh>))->Option<RetiredTerrainVisual>{
        let p=self.retired.as_mut()?;
        if p.created_tick!=tick||p.shell_claimed||p.old.request!=old_request||p.old.earth!=old_earth
            ||p.old.shell!=old_shell.0||p.old.shell_mesh!=old_shell.1
            ||p.new.request!=new_request||p.new.earth!=new_earth||p.new.shell!=new_shell.0||p.new.shell_mesh!=new_shell.1{return None;}
        p.shell_claimed=true;Some(p.marker())
    }
    /// A native late owner may renew only this exact already claimed visual
    /// after actual current material/camera/frost/geometry admission.
    pub(super) fn presented(&mut self,tick:u64,marker:RetiredTerrainVisual)->bool{
        let Some(p)=self.retired.as_mut()else{return false;};
        if !p.shell_claimed||p.marker()!=marker||tick.checked_sub(p.created_tick).is_none_or(|n|n>MAX_RETIRED_TICKS)
            ||p.presented_tick.is_some_and(|last|last.checked_add(1)!=Some(tick))
            ||p.presented_tick.is_none()&&p.created_tick!=tick{return false;}
        p.presented_tick=Some(tick);true
    }
    pub(super) fn take_retired(&mut self)->Option<RetiredTerrainPair>{self.clear_admissions();self.retired.take()}
}
fn source_actual(world:&World,s:&TerrainFadeSource,staged:bool)->bool{
    let Some(meshes)=world.get_resource::<Assets<Mesh>>()else{return false;};
    world.get::<GlobalStreamChunkPart>(s.earth).is_some_and(|m|m.request==s.request&&m.layer==StreamSurfaceLayer::Earth&&m.staged==staged)
        &&world.get::<RetiredTerrainVisual>(s.earth).is_none()&&world.get::<ChildOf>(s.earth).is_none()
        &&world.get::<Visibility>(s.earth)==Some(&if staged{Visibility::Hidden}else{Visibility::Visible})
        &&world.get::<InheritedVisibility>(s.earth).is_some_and(|v|v.get()!=staged)
        &&world.get::<Transform>(s.earth).is_some_and(|t|t.translation.is_finite()&&t.rotation.is_finite()&&t.scale==Vec3::ONE)
        &&world.get::<Mesh3d>(s.earth).is_some_and(|m|m.0==s.earth_mesh)&&meshes.get(&s.earth_mesh).is_some()
        &&world.get::<Children>(s.earth).is_some_and(|c|c.len()==1&&c.iter().next()==Some(s.shell))
        &&world.get::<ChildOf>(s.shell).is_some_and(|p|p.parent()==s.earth)
        &&world.get::<Visibility>(s.shell)==Some(&Visibility::Inherited)
        &&world.get::<InheritedVisibility>(s.shell).is_some_and(|v|v.get()!=staged)
        &&world.get::<Transform>(s.shell)==Some(&Transform::IDENTITY)
        &&world.get::<Mesh3d>(s.shell).is_some_and(|m|m.0==s.shell_mesh)&&meshes.get(&s.shell_mesh).is_some()
}
/// Release the exact root/asset owned by the retired queue. Native old snow
/// stays owned by GlobeSnow until claim; a never-claimed row removes its
/// own shell handle in the already existing native adoption/clear path.
fn restore_incoming(world:&mut World,owner:RetiredTerrainVisual){
    for entity in [owner.new_earth,owner.new_shell]{
        // The exact Entity generation + this owner's actual lease marker
        // is the range ownership, even if its Mesh3d was replaced in the
        // same frame. Never strand our old partial range on a new mesh,
        // never remove an independently replaced/foreign range.
        let Some(lease)=world.get::<TerrainFadeRangeLease>(entity).filter(|l|l.owner.same_source(owner))else{continue;};
        let exact=world.get::<VisibilityRange>(entity)==Some(&lease.range);
        let mut e=world.entity_mut(entity);
        if exact{
            e.remove::<VisibilityRange>();
            // Same handle; request normal specialization without LOD discard.
            if let Some(mut mesh)=e.get_mut::<Mesh3d>(){mesh.set_changed();}
        }
        e.remove::<TerrainFadeRangeLease>();
    }
}
pub(super) fn release_retired(world:&mut World,pair:RetiredTerrainPair)->bool{
    let own=pair.marker();restore_incoming(world,own);
    let root_missing=world.get_entity(own.old_earth).is_err();
    let root_owned=world.get::<RetiredTerrainVisual>(own.old_earth).is_none_or(|m|m.same_source(own))
        &&world.get::<GlobalStreamChunkPart>(own.old_earth).is_none()&&world.get::<ChildOf>(own.old_earth).is_none()
        &&world.get::<Mesh3d>(own.old_earth).is_some_and(|m|m.0.id()==own.old_earth_mesh);
    let shell_missing=world.get_entity(own.old_shell).is_err();
    let shell_owned=root_owned&&world.get::<Mesh3d>(own.old_shell).is_some_and(|m|m.0.id()==own.old_shell_mesh)
        &&world.get::<ChildOf>(own.old_shell).is_some_and(|p|p.parent()==own.old_earth);
    if root_owned{let _=world.despawn(own.old_earth);}
    let Some(mut meshes)=world.get_resource_mut::<Assets<Mesh>>()else{return false;};
    if own.shell_claimed&&(shell_owned||shell_missing){meshes.remove(own.old_shell_mesh);}
    (root_owned||root_missing)&&meshes.remove(own.old_earth_mesh).is_some()
}
/// A completely replaced stream must remove only its orphaned exact visual
/// root and its claimed old shell, never a new/foreign active Earth row.
pub(super) fn discard_orphans(world:&mut World){
    let mut q=world.query::<(Entity,&RetiredTerrainVisual)>();
    let rows:Vec<_>=q.iter(world).filter(|(e,m)|*e==m.old_earth).map(|(_,m)|*m).collect();
    for m in rows{
        restore_incoming(world,m);
        if world.get::<GlobalStreamChunkPart>(m.old_earth).is_some()||world.get::<ChildOf>(m.old_earth).is_some()
            ||world.get::<Mesh3d>(m.old_earth).is_none_or(|x|x.0.id()!=m.old_earth_mesh){continue;}
        let shell_owned=world.get::<Mesh3d>(m.old_shell).is_some_and(|x|x.0.id()==m.old_shell_mesh)
            &&world.get::<ChildOf>(m.old_shell).is_some_and(|p|p.parent()==m.old_earth);
        let _=world.despawn(m.old_earth);
        if let Some(mut meshes)=world.get_resource_mut::<Assets<Mesh>>(){
            meshes.remove(m.old_earth_mesh);
            if m.shell_claimed&&shell_owned{meshes.remove(m.old_shell_mesh);}
        }
    }
}
