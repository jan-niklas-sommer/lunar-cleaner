//! Narrow E255 classification of the six *inspected* Claude cabin models.
//! No generic name-only opt-out. Only the exact original four smoke leaves
//! and their one imported primitive can ever receive this cosmetic witness.
use crate::{
    global_decor_render::{building_paths, DecorBaseSlot, DecorFrostSlot, DecorIdentity, DecorScene},
    global_decor_stream::{DecorId, DecorLod},
    preview_scene_contact::SceneContactTag,
};
use bevy::{asset::AssetId, prelude::*, world_serialization::WorldAssetRoot};
use std::{collections::BTreeSet, path::Path};

#[derive(Clone, Copy)]
struct Cabin { model: &'static str, chimney_first_mesh: usize }
// Read directly from the original art/claude-cozy/villages/haeuser GLB JSON:
// these indices and the smoke Mesh2..5/Primitive0 are identical at LOD0/1/2.
const CABINS: [Cabin; 6] = [
    Cabin { model: "villages/haeuser/huette_ausguck", chimney_first_mesh: 24 },
    Cabin { model: "villages/haeuser/huette_baecker", chimney_first_mesh: 24 },
    Cabin { model: "villages/haeuser/huette_fischer", chimney_first_mesh: 18 },
    Cabin { model: "villages/haeuser/huette_foerster", chimney_first_mesh: 14 },
    Cabin { model: "villages/haeuser/huette_kraeuter", chimney_first_mesh: 15 },
    Cabin { model: "villages/haeuser/huette_weber", chimney_first_mesh: 12 },
];
const SMOKE: [&str; 4] = ["Rauch_0", "Rauch_1", "Rauch_2", "Rauch_3"];
const CHIMNEY: [&str; 4] = ["Frost_Kaminkopf_00", "Frost_Kaminkopf_01", "Frost_Kaminkopf_02", "Frost_Kaminkopf_03"];
const MAX_NODES: usize = 8192;

pub(crate) fn chimney_index(label: &str) -> Option<usize> {
    CHIMNEY.iter().position(|&s| s == label)
}
fn expected(cabin: Cabin, desc: DecorScene) -> String {
    let (main, frost) = building_paths(cabin.model, desc.lod);
    if desc.frost { frost } else { main }
}
fn source_path(world: &World, scene: Entity) -> Option<&Path> {
    Some(world.get::<WorldAssetRoot>(scene)?.0.path()?.path())
}
fn scene_spec(world: &World, scene: Entity) -> Option<(Cabin, DecorScene)> {
    let desc = *world.get::<DecorScene>(scene)?;
    if !matches!(desc.id, DecorId::Building(_)) { return None; }
    let name = world.get::<Name>(scene).map(Name::as_str);
    let path = source_path(world, scene);
    CABINS.into_iter().find(|&c| {
        let p = expected(c, desc);
        name == Some(p.as_str()) || path == Some(Path::new(&p))
    }).map(|c| (c, desc))
}
fn strict_source(world: &World, scene: Entity, cabin: Cabin, desc: DecorScene) -> Option<Entity> {
    let p = expected(cabin, desc);
    if world.get::<Name>(scene)?.as_str() != p { return None; }
    let source = world.get::<WorldAssetRoot>(scene)?.0.path()?;
    if source.path() != Path::new(&p) || source.label() != Some("Scene0")
        || source.source().as_str().is_some() { return None; }
    let slot = world.get::<ChildOf>(scene)?.parent();
    let root = world.get::<ChildOf>(slot)?.parent();
    let slot_ok = if desc.frost { world.get::<DecorFrostSlot>(slot).map(|s| s.0) }
        else { world.get::<DecorBaseSlot>(slot).map(|s| s.0) };
    (slot_ok == Some(desc.id) && world.get::<DecorIdentity>(root).map(|r| r.0) == Some(desc.id))
        .then_some(root)
}
fn named_root(world: &World, scene: Entity, mut e: Entity) -> bool {
    if world.get::<Name>(e).map(Name::as_str) != Some("Root") { return false; }
    // Bevy may have an imported scene container between Root and WorldAssetRoot.
    for _ in 0..16 {
        let Some(p) = world.get::<ChildOf>(e).map(ChildOf::parent) else { return false; };
        if p == scene { return true; }
        if world.get::<DecorScene>(p).is_some() || world.get::<Mesh3d>(p).is_some() { return false; }
        e = p;
    }
    false
}
fn exact_primitive(world: &World, scene: Entity, node: Entity, mesh: Entity,
    label: &str, mesh_index: usize, cabin: Cabin, desc: DecorScene) -> bool {
    let p = expected(cabin, desc);
    let name_ok = world.get::<Name>(node).map(Name::as_str) == Some(label);
    let parent_ok = world.get::<ChildOf>(node).map(ChildOf::parent)
        .is_some_and(|root| named_root(world, scene, root));
    let children_ok = world.get::<Children>(node).is_some_and(|c| c.len() == 1 && c.iter().next() == Some(mesh));
    let no_descendants = world.get::<Children>(mesh).is_none_or(|c| c.is_empty());
    let mesh_ok = world.get::<Mesh3d>(mesh).and_then(|h|h.0.path()).is_some_and(|path| {
        path.source().as_str().is_none() && path.path() == Path::new(&p)
            && path.label() == Some(format!("Mesh{mesh_index}/Primitive0").as_str())
    });
    name_ok && parent_ok && children_ok && no_descendants && mesh_ok
        && world.get::<ChildOf>(mesh).map(ChildOf::parent) == Some(node)
        && world.get::<Mesh3d>(node).is_none()
        && world.get::<MeshMaterial3d<StandardMaterial>>(mesh).is_some()
}

#[derive(Component)]
struct SmokeRig {
    id: DecorId,
    lod: DecorLod,
    owner: Entity,
    nodes: [Entity;4],
    primitives: [Entity;4],
    handles: [AssetId<Mesh>;4],
    rest: [Transform;4],
}
#[derive(Component, Clone, Copy)]
struct SmokePrimitive { scene: Entity, index: usize }

/// Validated live identity. A stale injected marker, switched GLB/LOD or
/// reparented mesh cannot exempt any wall/roof/other scene's primitive.
fn proved_smoke_primitive(world: &World, mesh: Entity) -> bool {
    let Some(mark) = world.get::<SmokePrimitive>(mesh) else { return false; };
    let Some(rig) = world.get::<SmokeRig>(mark.scene) else { return false; };
    let Some((cabin, desc)) = scene_spec(world, mark.scene) else { return false; };
    let i = mark.index;
    i < 4 && !desc.frost && desc.id == rig.id && desc.lod == rig.lod
        && rig.primitives[i] == mesh
        && strict_source(world, mark.scene, cabin, desc) == Some(rig.owner)
        && world.get::<Mesh3d>(mesh).is_some_and(|h| h.0.id() == rig.handles[i])
        && exact_primitive(world, mark.scene, rig.nodes[i], mesh, SMOKE[i], 2+i, cabin, desc)
}

pub fn is_smoke_primitive(world: &World, mesh: Entity) -> bool {
    proved_smoke_primitive(world, mesh)
        && world.get::<SceneContactTag>(mesh) == Some(&SceneContactTag::Ignore)
}

/// Before normal native entry tags and visible activation, prepare a loaded
/// pending base scene once. Return 0 for other assets; a watched hut with
/// missing/malformed evidence returns Err and must remain hidden.
pub fn prepare_authored_smoke(world: &mut World, scene: Entity) -> Result<usize, &'static str> {
    let Some((cabin, desc)) = scene_spec(world, scene) else { return Ok(0); };
    if desc.frost { return Ok(0); }
    if world.get::<SmokeRig>(scene).is_some() {
        return smoke_scene_ready(world, scene).then_some(4).ok_or("stale cabin smoke witness");
    }
    let owner = strict_source(world, scene, cabin, desc).ok_or("foreign cabin scene")?;
    let mut stack = vec![scene];
    let mut seen = BTreeSet::new();
    let mut found = [None;4];
    while let Some(e) = stack.pop() {
        if world.get_entity(e).is_err() || !seen.insert(e) || seen.len() > MAX_NODES {
            return Err("invalid cabin smoke hierarchy");
        }
        if let Some(i) = world.get::<Name>(e).and_then(|n| SMOKE.iter().position(|&s| s == n.as_str())) {
            if found[i].replace(e).is_some() { return Err("duplicate authored smoke node"); }
        }
        if let Some(children) = world.get::<Children>(e) { stack.extend(children.iter()); }
    }
    let [Some(a),Some(b),Some(c),Some(d)] = found else { return Err("incomplete original cabin smoke set"); };
    let nodes = [a,b,c,d];
    let mut rows = Vec::new();
    for (i,node) in nodes.into_iter().enumerate() {
        let mesh = world.get::<Children>(node).and_then(|c|c.iter().next()).ok_or("unloaded smoke primitive")?;
        if !exact_primitive(world, scene, node, mesh, SMOKE[i], 2+i, cabin, desc)
            || world.get::<SceneContactTag>(mesh).is_some_and(|tag| !matches!(tag, SceneContactTag::SolidBlocker | SceneContactTag::Ignore))
            || world.get::<Visibility>(node).is_none() {
            return Err("unproven authored smoke primitive");
        }
        let rest = *world.get::<Transform>(node).ok_or("missing smoke anchor")?;
        if !rest.translation.is_finite() || !rest.rotation.is_finite() || !rest.scale.is_finite()
            || rest.scale.min_element() <= 0. { return Err("invalid smoke rest transform"); }
        rows.push((mesh,world.get::<Mesh3d>(mesh).unwrap().0.id(),rest));
    }
    let primitives = std::array::from_fn(|i| rows[i].0);
    let handles = std::array::from_fn(|i| rows[i].1);
    let rest = std::array::from_fn(|i| rows[i].2);
    // Whole set preflighted; only these leaves and their actual primitive are
    // changed. Animated visibility belongs to E255; the source GLB is intact.
    world.entity_mut(scene).insert(SmokeRig { id: desc.id, lod: desc.lod, owner, nodes, primitives, handles, rest });
    for i in 0..4 {
        world.entity_mut(nodes[i]).insert(Visibility::Hidden);
        world.entity_mut(primitives[i]).insert((SceneContactTag::Ignore, SmokePrimitive { scene, index:i }));
    }
    Ok(4)
}

/// Required in the actual native activation gate as well as preparation.
pub fn smoke_scene_ready(world: &World, scene: Entity) -> bool {
    let Some((_, desc)) = scene_spec(world, scene) else { return true; };
    if desc.frost { return true; }
    world.get::<SmokeRig>(scene).is_some_and(|rig| rig.primitives.iter().all(|&e| is_smoke_primitive(world,e)))
}

/// Current exact base node plus its immutable authored rest transform.
pub fn smoke_node(world: &World, scene: Entity, node: Entity) -> Option<(u8, Transform)> {
    let rig = world.get::<SmokeRig>(scene)?;
    let i = rig.nodes.iter().position(|&e| e == node)?;
    is_smoke_primitive(world, rig.primitives[i]).then_some((i as u8, rig.rest[i]))
}

/// Same original two-node smoke subtree, after the existing cosmetic owner
/// chose its local pose in PostUpdate. Publish only those exact two propagated
/// components from the already current original parent. This is not a second
/// animation or generic hierarchy propagation, and never modifies a collider.
pub(crate) fn publish_smoke_pose(world:&mut World,scene:Entity,node:Entity)->bool{
    let prepared=(||{
        let rig=world.get::<SmokeRig>(scene)?;
        let i=rig.nodes.iter().position(|&e|e==node)?;let mesh=rig.primitives[i];
        if !is_smoke_primitive(world,mesh){return None;}
        let parent=world.get::<ChildOf>(node)?.parent();
        let parent_visible=world.get::<InheritedVisibility>(parent)?.get();
        let parent_pose=world.get::<GlobalTransform>(parent)?;
        let node_local=*world.get::<Transform>(node)?;
        let mesh_local=*world.get::<Transform>(mesh)?;
        let node_vis=*world.get::<Visibility>(node)?;
        let mesh_vis=*world.get::<Visibility>(mesh)?;
        // The existing owner only uses Hidden/Inherited. A forced-visible
        // primitive or an unknown parent is not its cosmetic publication.
        if node_vis==Visibility::Visible||mesh_vis==Visibility::Visible
            ||(node_vis==Visibility::Inherited&&(!parent_visible||mesh_vis!=Visibility::Inherited)){return None;}
        let node_global=parent_pose.mul_transform(node_local);
        let mesh_global=node_global.mul_transform(mesh_local);
        if !node_global.affine().is_finite()||!mesh_global.affine().is_finite()
            ||(node_vis==Visibility::Inherited&&node_local.scale.min_element()<=0.){return None;}
        // All four exact components must exist before either entity is edited.
        world.get::<GlobalTransform>(node)?;world.get::<GlobalTransform>(mesh)?;
        world.get::<InheritedVisibility>(node)?;world.get::<InheritedVisibility>(mesh)?;
        let show_node=node_vis==Visibility::Inherited&&parent_visible;
        let show_mesh=show_node&&mesh_vis==Visibility::Inherited;
        Some((mesh,node_global,mesh_global,show_node,show_mesh))
    })();
    let Some((mesh,node_global,mesh_global,show_node,show_mesh))=prepared else{return false;};
    let inherit=|show|if show{InheritedVisibility::VISIBLE}else{InheritedVisibility::HIDDEN};
    world.get_mut::<GlobalTransform>(node).unwrap().set_if_neq(node_global);
    world.get_mut::<GlobalTransform>(mesh).unwrap().set_if_neq(mesh_global);
    world.get_mut::<InheritedVisibility>(node).unwrap().set_if_neq(inherit(show_node));
    world.get_mut::<InheritedVisibility>(mesh).unwrap().set_if_neq(inherit(show_mesh));
    true
}

/// On loss of confirmed authority/scene eligibility, ensure that our exact
/// original cosmetic node AND its original primitive cannot remain visible in
/// the current render frame. Local transform ownership remains separate (an
/// authored AnimationPlayer may have legitimately started).
pub fn hide_smoke_if_owned(world: &mut World, scene: Entity, node: Entity) -> bool {
    let mesh = world.get::<SmokeRig>(scene).and_then(|r| {
        let i = r.nodes.iter().position(|&e| e == node)?;
        Some(r.primitives[i])
    }).filter(|&mesh| proved_smoke_primitive(world, mesh));
    let Some(mesh)=mesh else{return false;};
    if let Some(mut visibility)=world.get_mut::<Visibility>(node){visibility.set_if_neq(Visibility::Hidden);}
    for e in [node,mesh]{if let Some(mut actual)=world.get_mut::<InheritedVisibility>(e){
        actual.set_if_neq(InheritedVisibility::HIDDEN);
    }}
    true
}

/// Both actual base/frost GLBs must be the same inspected cabin and LOD,
/// mounted under the same retained identity. Non-cabins do not qualify.
pub(crate) fn paired_cabin(world: &World, base: Entity, frost: Entity, id: DecorId, lod: DecorLod) -> bool {
    let (Some((a,ad)), Some((b,bd))) = (scene_spec(world,base), scene_spec(world,frost)) else { return false; };
    if ad.frost || !bd.frost || a.model != b.model || ad.id != id || bd.id != id
        || ad.lod != lod || bd.lod != lod { return false; }
    let (Some(ar),Some(br)) = (strict_source(world,base,a,ad),strict_source(world,frost,b,bd)) else { return false; };
    ar == br && smoke_scene_ready(world,base)
}

/// Only source-stage actual paired chimney-rim snow primitives can enter the
/// existing building deformation route. Owned/deformed meshes continue to
/// use that owner's immutable Source record, not another scene-name match.
pub(crate) fn authored_chimney(world: &World, scene: Entity, node: Entity, mesh: Entity, label: &str) -> bool {
    let Some(i) = chimney_index(label) else { return false; };
    let Some((cabin, desc)) = scene_spec(world, scene) else { return false; };
    desc.frost && strict_source(world, scene, cabin, desc).is_some()
        && exact_primitive(world,scene,node,mesh,label,cabin.chimney_first_mesh+i,cabin,desc)
}


// Village-detail deposits are deliberately opt-in by exact future placement
// identity and original source. Existing cabins, base props, arbitrary scenes
// or similarly named user meshes must never inherit these permissions.
fn detail_deposit_model(slot:u8)->Option<(&'static str,&'static [(&'static str,usize,usize)])>{
    // Role count and exact first GLB mesh index, material Snow; inspected
    // original GLB node/mesh/material lists are identical for all three LODs.
    Some(match slot {
        128=>("villages/details/brunnen",&[("Frost_Rand",2,3)]),
        129|130=>("villages/details/bank",&[("Frost_Sitz",1,0),("Frost_Lehne",1,1)]),
        131=>("villages/details/wegweiser",&[("Frost_Brett",3,0),("Frost_Kopf",1,3)]),
        132=>("villages/details/hochbeet",&[("Frost_Beet",1,0),("Frost_Rand",4,1)]),
        133=>("villages/details/laternenmast",&[("Frost_Kopf",1,0),("Frost_Arm",1,1),("Frost_Fuss",1,2)]),
        // Woodpile has exclusively real roof/ice nodes (existing rules).
        135=>("villages/details/briefkasten",&[("Frost_Kasten",1,0)]),
        136=>("villages/details/zaun",&[("Frost_Pfosten",1,0),("Frost_Latte",7,1)]),
        137=>("villages/details/zaun_pfosten",&[("Frost_Pfosten",1,0)]),
        _=>return None,
    })
}
fn detail_mesh_index(slot:u8,label:&str)->Option<usize> {
    let (_,roles)=detail_deposit_model(slot)?;
    let (role,serial)=label.rsplit_once('_')?;
    if serial.len()!=2||!serial.bytes().all(|b|b.is_ascii_digit()){return None;}
    let index=serial.parse::<usize>().ok()?;
    roles.iter().find_map(|&(r,n,first)|(r==role&&index<n).then_some(first+index))
}
/// Extension hook for the existing building Y-normal deformation owner, NOT
/// a new melt implementation. Call only in the actual active geometry path,
/// then retain all existing vertex/opaque-material/datum/support validation.
/// The exact native collision/stream owner must have admitted the V2 plan.
pub(crate) fn original_village_detail_deposit(world:&World,scene:Entity,node:Entity,mesh:Entity,label:&str)->bool {
    let Some(desc)=world.get::<DecorScene>(scene)else{return false;};
    let DecorId::Building(id)=desc.id else{return false;};
    if !desc.frost{return false;}
    let Some(mesh_index)=detail_mesh_index(id.slot,label)else{return false;};
    let Some((model,_))=detail_deposit_model(id.slot)else{return false;};
    let (_,wanted)=building_paths(model,desc.lod);
    let source=world.get::<WorldAssetRoot>(scene).and_then(|r|r.0.path());
    if world.get::<Name>(scene).is_none_or(|n|n.as_str()!=wanted)
        ||source.is_none_or(|p|p.source().as_str().is_some()||p.path()!=Path::new(&wanted)||p.label()!=Some("Scene0")){return false;}
    let Some(slot)=world.get::<ChildOf>(scene).map(ChildOf::parent)else{return false;};
    let Some(root)=world.get::<ChildOf>(slot).map(ChildOf::parent)else{return false;};
    if world.get::<DecorFrostSlot>(slot).is_none_or(|s|s.0!=desc.id)
        ||world.get::<DecorIdentity>(root).is_none_or(|s|s.0!=desc.id)
        ||world.get::<Name>(node).is_none_or(|n|n.as_str()!=label)
        ||world.get::<ChildOf>(node).is_none_or(|p|!named_root(world,scene,p.parent()))
        ||world.get::<Children>(node).is_none_or(|c|c.len()!=1||c.iter().next()!=Some(mesh))
        ||world.get::<ChildOf>(mesh).map(ChildOf::parent)!=Some(node)
        ||world.get::<Children>(mesh).is_some_and(|c|!c.is_empty())
        ||world.get::<Mesh3d>(node).is_some()
        ||world.get::<bevy::gltf::GltfMaterialName>(mesh).is_none_or(|m|m.0!="Snow")
        ||world.get::<MeshMaterial3d<StandardMaterial>>(mesh).is_none(){return false;}
    world.get::<Mesh3d>(mesh).and_then(|h|h.0.path()).is_some_and(|p|{
        p.source().as_str().is_none()&&p.path()==Path::new(&wanted)
            &&p.label()==Some(format!("Mesh{mesh_index}/Primitive0").as_str())
    })
}

#[cfg(test)]
mod detail_frost_tests {
    use super::*;
    #[test]
    fn original_prop_role_allowlist_is_not_generic_frost_name_permission(){
        assert_eq!(detail_mesh_index(129,"Frost_Sitz_00"),Some(0));
        assert_eq!(detail_mesh_index(136,"Frost_Latte_06"),Some(7));
        assert_eq!(detail_mesh_index(132,"Frost_Rand_03"),Some(4));
        for (slot,label) in [(0,"Frost_Sitz_00"),(128,"Frost_Rand_02"),(129,"Frost_Sitz_01"),
            (136,"Frost_Latte_07"),(137,"Frost_Latte_00"),(133,"Frost_Kopf_0"),(135,"Frost_Kasten_X0"),
            (134,"Frost_Unknown_00")] {assert!(detail_mesh_index(slot,label).is_none());}
    }
}
