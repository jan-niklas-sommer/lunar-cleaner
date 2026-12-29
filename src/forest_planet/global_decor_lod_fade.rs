//! E256: bounded hidden outgoing decor handoff. This module has no scene,
//! frost, physics or balance authority and never makes an old LOD visible.
//! A separate native presenter supplies actual prior proof, consumes a handoff
//! after current object synchronization and owns every subsequent visual lease.
use super::{DecorBaseSlot,DecorCurrentLod,DecorIdentity,DecorScene};
use crate::global_decor_stream::{DecorId,DecorLod};
use bevy::prelude::*;
use std::collections::{BTreeMap,BTreeSet};

pub(crate) const MAX_ADMISSIONS:usize=48;
pub(crate) const MAX_RETIREMENTS:usize=4;
pub(crate) const MAX_RETIRED_NODES:usize=128;

/// The exact previously current source token accepted by the native presenter.
/// No claim about its present material/frost state is made from this token alone.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct DecorFadeAdmission{
    pub id:DecorId,pub root:Entity,pub old_scene:Entity,pub old_lod:DecorLod,
}

/// The single stable root and both actual loaded instances. Only new_scene
/// becomes active in GlobalDecorRender; old_scene is already entirely hidden.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct RetiredDecorPair{
    pub id:DecorId,pub root:Entity,pub slot:Entity,pub old_scene:Entity,pub new_scene:Entity,
    pub old_lod:DecorLod,pub new_lod:DecorLod,
}
impl RetiredDecorPair{
    fn admission(self)->DecorFadeAdmission{
        DecorFadeAdmission{id:self.id,root:self.root,old_scene:self.old_scene,old_lod:self.old_lod}
    }
}
/// Exact ownership marker for cleanup even after the canonical source changes.
/// The native consumer must additionally strip the old scene's canonical
/// geometry association and explicitly ignore all old meshes before any show.
#[derive(Component,Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct RetiredDecorVisual(pub RetiredDecorPair);

/// Installed only by an explicit native visual candidate. Ordinary callers
/// and standalone CPU fixtures do not create this resource or extra scenes.
#[derive(Resource,Default)]
pub(crate) struct DecorFadeQueue{
    admissions:BTreeMap<DecorId,DecorFadeAdmission>,
    retired:Vec<RetiredDecorPair>,
}
impl DecorFadeQueue{
    /// Replace, never accumulate, the native presenter's bounded current
    /// admission list. Reject ambiguity rather than silently choose a duplicate.
    pub(crate) fn replace_admissions(&mut self,rows:impl IntoIterator<Item=DecorFadeAdmission>)->bool{
        let mut next=BTreeMap::new();
        for row in rows.into_iter().take(MAX_ADMISSIONS+1){
            if !matches!(row.id,DecorId::Vegetation(_))||row.root==row.old_scene
                ||next.len()==MAX_ADMISSIONS||next.insert(row.id,row).is_some(){
                self.admissions.clear();return false;
            }
        }
        self.admissions=next;true
    }
    pub(crate) fn clear_admissions(&mut self){self.admissions.clear();}
    /// Consume these hidden handoffs once after real native current visibility.
    /// The caller must either validate/own each resulting visual or discard it.
    pub(crate) fn take_retired(&mut self)->Vec<RetiredDecorPair>{std::mem::take(&mut self.retired)}
}

fn exact_scene(world:&World,entity:Entity,pair:RetiredDecorPair,lod:DecorLod)->bool{
    world.get::<DecorScene>(entity).is_some_and(|s|s.id==pair.id&&s.lod==lod&&!s.frost)
        &&world.get::<ChildOf>(entity).is_some_and(|p|p.parent()==pair.slot)
        &&world.get::<RetiredDecorVisual>(entity).is_none()
}
/// Preflight the complete same original scene subtree before changing it.
/// Parent-only Visibility is insufficient in Update: inherited mesh visibility
/// could still be from the previous frame until normal propagation, letting an
/// old collider block the new scene. Hide each actual inherited node at once.
fn hidden_subtree(world:&World,scene:Entity)->Option<Vec<Entity>>{
    if world.get::<Visibility>(scene).is_none()||world.get::<InheritedVisibility>(scene).is_none(){return None;}
    let mut stack=vec![scene];let mut seen=BTreeSet::new();let mut inherited=Vec::new();
    while let Some(entity)=stack.pop(){
        if seen.len()>=MAX_RETIRED_NODES||!seen.insert(entity)||world.get_entity(entity).is_err()
            ||entity!=scene&&(world.get::<DecorScene>(entity).is_some()||world.get::<DecorIdentity>(entity).is_some()
                // A forced Visible child ignores a hidden ancestor during
                // Bevy propagation. Never retain such a scene as hidden.
                ||world.get::<Visibility>(entity)==Some(&Visibility::Visible)){
            return None;
        }
        if world.get::<InheritedVisibility>(entity).is_some(){inherited.push(entity);}
        else if world.get::<Mesh3d>(entity).is_some(){return None;}
        if world.get::<Mesh3d>(entity).is_some()&&world.get::<Visibility>(entity).is_none(){return None;}
        if let Some(children)=world.get::<Children>(entity){
            for child in children.iter(){
                if world.get::<ChildOf>(child).is_none_or(|p|p.parent()!=entity)
                    ||stack.len()+seen.len()>=MAX_RETIRED_NODES{return None;}
                stack.push(child);
            }
        }
    }
    Some(inherited)
}

/// On failure the established immediate despawn/activation path still runs.
/// On success the caller must still replace its sole active pair immediately.
pub(super) fn retire_hidden(world:&mut World,pair:RetiredDecorPair)->bool{
    if !matches!(pair.id,DecorId::Vegetation(_))||pair.old_scene==pair.new_scene||pair.old_lod==pair.new_lod
        ||world.get::<DecorIdentity>(pair.root).is_none_or(|id|id.0!=pair.id)
        ||world.get::<DecorCurrentLod>(pair.root).is_none_or(|lod|lod.0!=pair.old_lod)
        ||world.get::<DecorBaseSlot>(pair.slot).is_none_or(|slot|slot.0!=pair.id)
        ||world.get::<ChildOf>(pair.slot).is_none_or(|p|p.parent()!=pair.root)
        ||!exact_scene(world,pair.old_scene,pair,pair.old_lod)||!exact_scene(world,pair.new_scene,pair,pair.new_lod){return false;}
    let Some(queue)=world.get_resource::<DecorFadeQueue>()else{return false;};
    if queue.retired.len()>=MAX_RETIREMENTS||queue.admissions.get(&pair.id)!=Some(&pair.admission())
        ||queue.retired.iter().any(|old|old.id==pair.id||old.old_scene==pair.old_scene){return false;}
    let Some(inherited)=hidden_subtree(world,pair.old_scene)else{return false;};
    // All old drawable entities are immediately outside inherited visibility,
    // even for another same-Update contact query before VisibilityPropagate.
    world.entity_mut(pair.old_scene).insert((Visibility::Hidden,RetiredDecorVisual(pair)));
    for entity in inherited{world.entity_mut(entity).insert(InheritedVisibility::HIDDEN);}
    let mut queue=world.resource_mut::<DecorFadeQueue>();
    queue.admissions.remove(&pair.id);queue.retired.push(pair);
    true
}

/// Only release the exact old instance we actually retired; never a canonical
/// root, original source asset, shared mesh or a foreign/reused entity.
pub(crate) fn discard(world:&mut World,pair:RetiredDecorPair){
    if world.get::<RetiredDecorVisual>(pair.old_scene)==Some(&RetiredDecorVisual(pair)){
        let _=world.despawn(pair.old_scene);
    }
}
/// Unclaimed handoffs may never survive into another activation tick. This
/// also gives the native owner an immediate bounded end-session cleanup.
pub(crate) fn discard_unclaimed(world:&mut World){
    let Some(mut queue)=world.get_resource_mut::<DecorFadeQueue>()else{return;};
    let rows=queue.take_retired();drop(queue);
    for pair in rows{discard(world,pair);}
}
