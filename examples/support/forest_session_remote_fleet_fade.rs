//! E256/E267: optional HD Guest chassis draw handover. Entirely visual.
//! Not a seat/heat/physics source. Installed by the selected Fleet visual pass.
use super::*;
use bevy::{asset::AssetId,camera::visibility::{RenderLayers,VisibilityRange},core_pipeline::prepass::DeferredPrepass,
    gltf::GltfMaterialName,light::NotShadowCaster,material::OpaqueRendererMethod};
use std::collections::{BTreeMap,BTreeSet};

type MeshMat=(AssetId<Mesh>,AssetId<StandardMaterial>);
#[derive(Component,Clone,PartialEq)]
struct Lease{old:Entity,new:Entity,material:MeshMat,outgoing:bool,range:VisibilityRange}
struct Pair{key:RigKey,old:Entity,new:Entity,old_lod:u8,new_lod:u8,started:Option<(Entity,f64)>,leases:BTreeMap<Entity,Lease>}
#[derive(Resource,Default)]
pub(in crate::native_fleet) struct RemoteFade{pair:Option<Pair>}
impl RemoteFade{
    pub(super) fn offer(&mut self,old:Entity,new:Entity,old_lod:u8,new_lod:u8,key:RigKey){
        if self.pair.is_none()&&old!=new&&old_lod<3&&new_lod<3&&old_lod!=new_lod{
            self.pair=Some(Pair{key,old,new,old_lod,new_lod,started:None,leases:BTreeMap::new()});
        }
    }
    pub(super) fn twin_for(&self,key:RigKey,new:Entity)->Option<Entity>{
        self.pair.as_ref().filter(|p|p.key==key&&p.new==new).map(|p|p.old)
    }
}
pub(crate) fn install_remote_fade(app:&mut App){app.init_resource::<RemoteFade>();}

fn stop(w:&mut World,p:Pair){
    for (entity,l) in p.leases{
        if let Ok(mut e)=w.get_entity_mut(entity){
            if e.get::<Lease>()!=Some(&l){continue;}
            if e.get::<VisibilityRange>()==Some(&l.range){
                e.remove::<VisibilityRange>();
                if let Some(mut m)=e.get_mut::<MeshMaterial3d<StandardMaterial>>(){m.set_changed();}
            }
            e.remove::<Lease>();
        }
    }
    // Old, uniquely detached by the presenter, not incoming or a reused entity.
    if w.get::<RemoteFleetRig>(p.old).is_none(){let _=w.despawn(p.old);}
}
fn camera(w:&mut World)->Option<(Entity,Vec3,f64)>{
    if w.get_resource::<NativeVisualRig>()?.options.quality==CozyQuality::Low{return None;}
    let mut q=w.query_filtered::<(Entity,&Camera,&Projection,&GlobalTransform,Has<GlobalCamera>,Option<&RenderLayers>,Has<DeferredPrepass>),With<Camera3d>>();
    let mut active=q.iter(w).filter(|(_,c,..)|c.is_active);let (e,c,p,t,game,layers,deferred)=active.next()?;
    if active.next().is_some()||!game||deferred||!matches!(p,Projection::Perspective(_))
        ||layers.is_some_and(|l|l!=&RenderLayers::layer(0))||c.physical_viewport_size().is_none_or(|v|v.min_element()==0){return None;}
    let eye=t.translation();let now=w.get_resource::<Time>()?.elapsed_secs_f64();
    (eye.is_finite()&&now.is_finite()).then_some((e,eye,now))
}
/// Bounded by actual HD source headers (largest rig: 97 nodes, 69 primitives).
/// Count concrete original source mesh/material pairs with multiplicity; never
/// apply dither to an unverified effect/attached avatar or a subset of a chassis.
fn mesh_rows(w:&World,root:Entity,key:RigKey,lod:u8)->Option<Vec<(Entity,MeshMat)>>{
    let bank=w.get_resource::<VerifiedHdFleetModelBank>()?;let models=w.get_resource::<NativeFleetOriginals>()?;
    let server=w.get_resource::<AssetServer>()?;let scenes=w.get_resource::<Assets<WorldAsset>>()?;
    let source=models.original_source(Some(bank),server,scenes,key.tier.index(),lod,false)?;
    if w.get::<ChildOf>(root).is_some()||w.get::<Visibility>(root)!=Some(&Visibility::Inherited)
        ||w.get::<WorldAssetRoot>(root)?.0.id()!=source.0.id(){return None;}
    let source=&scenes.get(&source.0)?.world;
    let mut q=source.try_query::<(&Mesh3d,&MeshMaterial3d<StandardMaterial>)>()?;
    let mut originals=BTreeMap::new();
    for (i,(m,s)) in q.iter(source).enumerate(){
        if i>=69{return None;}
        *originals.entry((m.0.id(),s.0.id())).or_insert(0usize)+=1;
    }
    const MAX:usize=128;
    let inst=**w.get::<WorldInstance>(root)?;let spawner=w.get_resource::<WorldInstanceSpawner>()?;
    if !spawner.instance_is_ready(inst){return None;}
    let imported:BTreeSet<_>=spawner.iter_instance_entities(inst).take(MAX+1).collect();
    if imported.is_empty()||imported.len()>MAX{return None;}
    let materials=w.get_resource::<Assets<StandardMaterial>>()?;let meshes=w.get_resource::<Assets<Mesh>>()?;
    let mut rows=Vec::new();let mut seen=BTreeSet::new();let mut stack=vec![root];
    while let Some(e)=stack.pop(){
        if !seen.insert(e)||seen.len()>MAX+1||e!=root&&!imported.contains(&e){return None;}
        if let Some(kids)=w.get::<Children>(e){for kid in kids.iter(){
            if stack.len()+seen.len()>MAX||w.get::<ChildOf>(kid)?.parent()!=e{return None;}
            stack.push(kid);
        }}
        if w.get::<RenderLayers>(e).is_some_and(|l|l!=&RenderLayers::layer(0)){return None;}
        match (w.get::<Mesh3d>(e),w.get::<MeshMaterial3d<StandardMaterial>>(e)){
            (None,None)=>continue,
            (Some(mesh),Some(mat))=>{
                let pair=(mesh.0.id(),mat.0.id());let n=originals.get_mut(&pair)?;*n=n.checked_sub(1)?;
                let material=materials.get(pair.1)?;
                if meshes.get(pair.0).is_none()||w.get::<SceneContactTag>(e)!=Some(&SceneContactTag::Ignore)
                    ||material.unlit||material.specular_transmission!=0.||material.diffuse_transmission!=0.
                    ||material.opaque_render_method==OpaqueRendererMethod::Deferred{return None;}
                let name=w.get::<GltfMaterialName>(e)?.0.as_str();
                match material.alpha_mode{AlphaMode::Opaque if name!="Glass"=>{},AlphaMode::Blend if name=="Glass"=>{},_=>return None}
                rows.push((e,pair));
            },
            _=>return None,
        }
    }
    (seen.len()==imported.len()+1&&!rows.is_empty()&&originals.values().all(|n|*n==0)).then_some(rows)
}
fn leases(w:&World,p:&Pair,eye:Vec3,eased:f32)->Option<BTreeMap<Entity,Lease>>{
    let rig=w.get::<RemoteFleetRig>(p.new)?;
    if rig.key!=p.key||rig.lod!=p.new_lod||w.get::<RemoteFleetAssetReady>(p.new).is_none()
        ||w.get::<RemoteFleetRig>(p.old).is_some()||w.get::<RemoteFleetWorkRead>(p.old).is_some()
        ||w.get::<Transform>(p.new)?!=w.get::<Transform>(p.old)?{return None;}
    let mut result=BTreeMap::new();
    for (out,root,level) in [(true,p.old,p.old_lod),(false,p.new,p.new_lod)]{
        for (e,mat) in mesh_rows(w,root,p.key,level)?{
            let d=w.get::<GlobalTransform>(e)?.translation().distance(eye);
            let(a,b)=crate::native_visuals::fade_palette::pair(d,eased)?;
            if !a.is_visible_at_all(d)||!b.is_visible_at_all(d){return None;}
            match p.leases.get(&e){
                Some(l) if l.material==mat&&w.get::<Lease>(e)==Some(l)&&w.get::<VisibilityRange>(e)==Some(&l.range)=>{},
                None if p.leases.is_empty()&&w.get::<Lease>(e).is_none()&&w.get::<VisibilityRange>(e).is_none()=>{},
                _=>return None,
            }
            if result.insert(e,Lease{old:p.old,new:p.new,material:mat,outgoing:out,range:if out{a}else{b}}).is_some(){return None;}
        }
    }
    if !p.leases.is_empty()&&p.leases.len()!=result.len(){return None;}
    Some(result)
}
fn compatible_ranges(w:&mut World,p:&Pair)->bool{
    // One finite renderer-wide palette. Don't silently ignore an unknown
    // producer, and don't recognize our own ranges merely by their values.
    let mut existing=w.query::<(Entity,&VisibilityRange,Option<&Lease>)>();
    let mut count=0usize;
    for(e,r,tag) in existing.iter(w){
        if let Some(l)=p.leases.get(&e){
            if tag!=Some(l)||&l.range!=r||w.get::<Mesh3d>(e).is_none_or(|m|m.0.id()!=l.material.0){
                return false;
            }
            count+=1;
        }else if tag.is_some()||!crate::native_visuals::fade_palette::other_known_range(w,e,r){
            return false;
        }
    }
    count==p.leases.len()
}
pub(crate) fn synchronize_remote_fade(w:&mut World){
    let Some(mut p)=w.get_resource_mut::<RemoteFade>().and_then(|mut s|s.pair.take())else{return;};
    let checked=(||{
        // Presenter reset each Update, only its current accepted key and two
        // specific roots can extend this lease (including during reconnect).
        let row=w.get_resource::<RemoteFleetArtRead>()?.current_visual_roots()?;
        if row!=(p.key.world,p.key.session,p.key.generation,p.key.tier,p.new,Some(p.old)){return None;}
        let (cam,eye,now)=camera(w)?;let (first_cam,start)=*p.started.get_or_insert((cam,now));
        if cam!=first_cam||!compatible_ranges(w,&p){return None;}
        let eased=crate::native_visuals::fade_palette::clock::sample(start,now)?;
        leases(w,&p,eye,eased)
    })();
    let Some(rows)=checked else{stop(w,p);return;};
    for (&e,l) in &rows{
        let first=!p.leases.contains_key(&e);
        let mut node=w.entity_mut(e);
        if first{
            if let Some(mut material)=node.get_mut::<MeshMaterial3d<StandardMaterial>>(){material.set_changed();}
            if l.outgoing{node.insert(NotShadowCaster);}
        }
        if first||node.get::<Lease>()!=Some(l){node.insert((l.clone(),l.range.clone()));}
    }
    p.leases=rows;w.resource_mut::<RemoteFade>().pair=Some(p);
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn only_same_chassis_may_keep_one_visual_twin(){
        let mut s=RemoteFade::default();let mut w=World::new();
        let a=w.spawn_empty().id();let b=w.spawn_empty().id();let c=w.spawn_empty().id();
        let k=RigKey{world:replica::WorldIdentity{epoch:3,profile:7},session:1,generation:2,tier:FleetTier::Unimog};
        s.offer(a,b,1,1,k);assert_eq!(s.twin_for(k,b),None);
        s.offer(a,b,1,2,k);s.offer(b,c,2,1,k);
        assert_eq!(s.twin_for(k,b),Some(a));assert_eq!(s.twin_for(k,c),None);
        assert_eq!(s.twin_for(RigKey{session:2,..k},b),None);
    }
    #[test]
    fn completion_restores_current_stock_draw_and_never_touches_a_foreign_range(){
        let mut w=World::new();let old=w.spawn_empty().id();let new=w.spawn_empty().id();
        let k=RigKey{world:replica::WorldIdentity{epoch:3,profile:7},session:1,generation:2,tier:FleetTier::Unimog};
        let mesh=Mesh3d::default();let mat=MeshMaterial3d::<StandardMaterial>::default();
        let (_,inc)=crate::native_visuals::fade_palette::pair(80.,0.5).unwrap();
        let(other,_)=crate::native_visuals::fade_palette::pair(80.,0.25).unwrap();
        let lease=Lease{old,new,material:(mesh.0.id(),mat.0.id()),outgoing:false,range:inc.clone()};
        let ours=w.spawn((ChildOf(new),mesh.clone(),mat.clone(),lease.clone(),inc.clone())).id();
        let changed=w.spawn((ChildOf(new),mesh,mat,lease.clone(),other.clone())).id();
        let pair=Pair{key:k,old,new,old_lod:1,new_lod:2,started:None,
            leases:[(ours,lease.clone()),(changed,lease)].into()};
        w.clear_trackers();stop(&mut w,pair);
        assert!(w.get_entity(old).is_err()&&w.get_entity(new).is_ok());
        assert!(w.get::<VisibilityRange>(ours).is_none()&&w.get::<Lease>(ours).is_none());
        assert_eq!(w.get::<VisibilityRange>(changed),Some(&other));
        assert!(w.get::<Lease>(changed).is_none());
        assert!(w.entity(ours).get_ref::<MeshMaterial3d<StandardMaterial>>().unwrap().is_changed());
        assert!(!w.entity(changed).get_ref::<MeshMaterial3d<StandardMaterial>>().unwrap().is_changed());
    }
}
