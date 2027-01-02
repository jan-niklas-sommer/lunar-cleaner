//! E281 stable spherical tree icicles, using only the verified original GLB
//! contact anchors shared with the local entry. Real visible cone triangles
//! use the existing generated object-frost attachment; no alternate mark,
//! ground/wallet authority, cap mesh, or speculative contact.
#[path = "vegetation_icicle_anchors.rs"]
mod anchors;
#[path = "owner_tree_bank.rs"]
pub(crate) mod owner_tree_bank;
use owner_tree_bank::VerifiedOwnerTreeBank;
use crate::{
    global_decor_render::{
        DecorBaseSlot, DecorBodyPose, DecorCurrentLod, DecorIdentity, DecorScene,
    },
    global_decor_stream::{DecorId, DecorLod},
    global_object_frost::{
        ConfirmedObjectFrostRead, ObjectFrostSite, ObjectPresentationStamp, ObjectSurface,
        VegetationFrostAttachment, active_geometry, frost_contact_tag, object_site_at_mesh_point,
    },
    preview_scene_contact::{SceneContactTag,set_component_if_changed,PublishedContactBounds},
    preview_snow_coverage::SnowCoverageMode,
    preview_streaming_mesh::LocalFrame,
};
use bevy::{
    camera::primitives::Aabb, light::NotShadowCaster, material::OpaqueRendererMethod,
    gltf::GltfAssetLabel, math::DVec3, mesh::VertexAttributeValues, prelude::*,
    world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner},
};
use std::{collections::{BTreeMap, BTreeSet},path::Path};
const MAX_SCENES: usize = 4096;
const MAX_TREE_SOURCES: usize = 256;
const MAX_SOURCE_NODES: usize = 8192;
const MAX_ICICLES_PER_TREE: usize = 3;
const MAX_ROOT_SCALE: f32 = 1.25;
const THAW_RATE: f32 = 2.1; // existing local anchored retraction, no alpha
const HIDDEN_FRACTION: f32 = 0.012;
const AXIS_STEPS: usize = 8; // max .45*1.25/16 axial error < .036m; radius < .049m

/// Native global art only. Preserve every original cone position, normal, UV,
/// index and measured support dimension; add just a linear RGB vertex tint.
/// The authored cone's +Y tip points down after the hanging transform, so the
/// cloudy attachment transitions smoothly into cooler blue ice at the tip.
fn native_ice_mesh() -> Mesh {
    let mut mesh = Mesh::from(Cone::new(anchors::ICE_CONE_RADIUS_M, 1.));
    let Ok(VertexAttributeValues::Float32x3(positions)) =
        mesh.try_attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return mesh;
    };
    let frosted_base = Vec3::new(0.76, 0.88, 0.96);
    let blue_tip = Vec3::new(0.37, 0.61, 0.81);
    let pigment = positions
        .iter()
        .map(|p| {
            let t = (p[1] + 0.5).clamp(0., 1.);
            frosted_base.lerp(blue_tip, t).extend(1.).to_array()
        })
        .collect::<Vec<_>>();
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, pigment);
    mesh
}

/// Opaque dielectric ice with a modest forward PBR highlight, not metallic
/// blue plastic or a transparency-dependent second mesh/coverage layer.
fn native_ice_material() -> StandardMaterial {
    StandardMaterial {
        base_color: Color::WHITE,
        alpha_mode: AlphaMode::Opaque,
        opaque_render_method: OpaqueRendererMethod::Forward,
        metallic: 0.,
        perceptual_roughness: 0.43,
        reflectance: 0.44,
        ior: 1.31,
        clearcoat: 0.22,
        clearcoat_perceptual_roughness: 0.28,
        ..default()
    }
}

#[derive(Clone, Copy, Debug)]
struct Source {
    id: DecorId,
    root: Entity,
    scene: Entity,
    pose: DecorBodyPose,
    stem: &'static str,
    anchors: [Option<[f32; 4]>; MAX_ICICLES_PER_TREE],
    mask:u8,
    hd:bool,
}
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct GlobalTreeIcicle {
    pub id: DecorId,
    pub index: u8,
    /// Immutable original model coordinate and measured physical support radius.
    pub anchor_model: Vec3,
    pub radius_model: f32,
    pub full_length_model: f32,
    pub fraction: f32,
}
struct Ice {
    entity: Entity,
    model: GlobalTreeIcicle,
    target: f32,
    confirmed:bool,
}
struct Tree {
    source: Source,
    ice: Vec<Ice>,
    applied: Option<ObjectPresentationStamp>,
}
#[derive(Default, Debug, Clone, Copy)]
pub struct IcicleStats {
    pub authority_available: bool,
    pub trees: usize,
    pub resident: usize,
    pub built: usize,
    pub removed: usize,
    pub updated: usize,
    pub deferred: usize,
}
#[derive(Resource, Default)]
pub struct GlobalVegetationIcicles {
    trees: BTreeMap<DecorId, Tree>,
    revision: Option<ObjectPresentationStamp>,
    /// Presentation-only comparison cache, never an object-mark owner.
    versions: crate::global_object_frost::presentation_cache::Versions,
    mesh: Option<Handle<Mesh>>,
    material: Option<Handle<StandardMaterial>>,
    // None=historical bank, Some(None)=invalid HD proof, Some(Some(tag))=actual verified HD bytes.
    bank_identity:Option<Option<u64>>,
    hd_sources:BTreeMap<(&'static str,u8),AssetId<WorldAsset>>,
}
fn visible(world: &World, e: Entity) -> bool {
    world.get_entity(e).is_ok()
        && !world
            .get::<Visibility>(e)
            .is_some_and(|v| *v == Visibility::Hidden)
        && !world
            .get::<InheritedVisibility>(e)
            .is_some_and(|v| !v.get())
}
fn lod_num(lod: DecorLod) -> u8 {
    match lod {
        DecorLod::Lod0 => 0,
        DecorLod::Lod1 => 1,
        DecorLod::Lod2 => 2,
    }
}
fn approved_path(path: &str, lod: DecorLod,bank:Option<&VerifiedOwnerTreeBank>) -> Option<(&'static str, [Option<[f32;4]>;MAX_ICICLES_PER_TREE],u8)> {
    let suffix = match lod { DecorLod::Lod0 => "_lod0.glb", DecorLod::Lod1 => "_lod1.glb", DecorLod::Lod2 => "_lod2.glb" };
    let stem = path.strip_prefix("forest/nature/")?.strip_suffix(suffix)?;
    if let Some(bank)=bank {
        // Same runtime path does NOT imply same physical canopy. Only the
        // actual verified HD token admits this exact measured LOD0 slot table.
        let measured=bank.family(stem)?;
        if measured.slots.iter().all(Option::is_none){return None;} // actual dead tree: no canopy slot
        return Some((measured.stem,measured.slots,measured.masks[usize::from(lod_num(lod))]));
    }
    // Historical exact original family/LOD support remains unchanged.
    let (canonical, _, lod0, table) = anchors::TREES.iter().find(|(s, _, _, _)| *s == stem)?;
    if (*lod0 && lod != DecorLod::Lod0) || table.is_empty() || table.len() > MAX_ICICLES_PER_TREE {
        return None;
    }
    let mut slots=[None;MAX_ICICLES_PER_TREE];for (i,&a) in table.iter().enumerate(){slots[i]=Some(a);}
    Some((*canonical,slots,(1u8<<table.len())-1))
}
fn verified_hd_scene(world:&World,bank:&VerifiedOwnerTreeBank,scene:Entity,path:&str,stem:&'static str,lod:DecorLod,
    sources:&mut BTreeMap<(&'static str,u8),AssetId<WorldAsset>>)->Option<()> {
    bank.profile_tag()?;
    let id=world.get::<WorldAssetRoot>(scene)?.0.id();
    let asset_server=world.get_resource::<AssetServer>()?;
    let actual=asset_server.get_path(id)?;let expected=GltfAssetLabel::Scene(0).from_asset(path.to_owned());
    if actual.path()!=expected.path()||actual.label()!=expected.label()||actual.source()!=expected.source()
        ||!world.get_resource::<WorldInstanceSpawner>()?.instance_is_ready(**world.get::<WorldInstance>(scene)?)
        ||world.get::<Transform>(scene)!=Some(&Transform::IDENTITY){return None;}
    let key=(stem,lod_num(lod));
    if sources.get(&key)!=Some(&id){
        if !bank.unchanged_file(Path::new(path)){return None;}sources.insert(key,id);
    }
    Some(())
}
fn valid_pose(p: DecorBodyPose) -> bool {
    p.scale.is_finite()
        && p.scale.min_element() > 0.
        && p.scale.max_element() <= MAX_ROOT_SCALE + 1e-5
        && (p.scale.max_element() - p.scale.min_element()).abs() <= 1e-5
        && LocalFrame::from_axes(p.origin, p.x, p.y, p.z).is_ok()
}
fn ready_source(world: &World, s: &Source, frame: LocalFrame) -> bool {
    #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
    let _ready_span = bevy::log::info_span!("forest_vegetation_icicle_ready_source").entered();
    let Some(meshes) = world.get_resource::<Assets<Mesh>>() else {
        return false;
    };
    let mut todo = vec![s.scene];
    let mut visited = BTreeSet::new();
    let mut found = false;
    while let Some(e) = todo.pop() {
        if !visited.insert(e) || visited.len() > MAX_SOURCE_NODES {
            return false;
        }
        if !visible(world, e) {
            continue;
        }
        if let Some(children) = world.get::<Children>(e) {
            todo.extend(children.iter());
        }
        let Some(handle) = world.get::<Mesh3d>(e) else {
            continue;
        };
        let Some(mesh) = meshes.get(&handle.0) else {
            return false;
        };
        if mesh.count_vertices() < 3 {
            return false;
        }
        let Ok(g) = active_geometry(world, e) else {
            return false;
        };
        if g.id != s.id
            || g.scene != s.scene
            || g.surface != ObjectSurface::VegetationSource
            || object_site_at_mesh_point(world, e, frame, Vec3::ZERO).is_err()
        {
            return false;
        }
        found = true;
    }
    found
}
fn sources(world: &mut World, frame: LocalFrame, observer: DVec3,
    hd_sources:&mut BTreeMap<(&'static str,u8),AssetId<WorldAsset>>) -> Option<Vec<Source>> {
    #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
    let _sources_span = bevy::log::info_span!("forest_vegetation_icicle_sources").entered();
    let mut q = world.query::<(Entity, &DecorScene, &ChildOf, &Name)>();
    let mut all = Vec::new();
    // Query only once, borrow the Name in-place, and filter before creating a
    // candidate. Preserve the same malformed-world upper bound.
    for (index, (scene, s, parent, name)) in q.iter(world).take(MAX_SCENES + 1).enumerate() {
        if index == MAX_SCENES { return None; }
        let slot = parent.parent();
        let path = name.as_str();
        if s.frost
            || !matches!(s.id, DecorId::Vegetation(_))
            || !visible(world, scene)
            || !visible(world, slot)
        {
            continue;
        }
        let bank=world.get_resource::<VerifiedOwnerTreeBank>();
        let Some((stem,table,mask))=approved_path(path,s.lod,bank)else{continue;};
        if let Some(bank)=bank{
            if verified_hd_scene(world,bank,scene,path,stem,s.lod,hd_sources).is_none(){continue;}
        }
        let Some(root) = world.get::<ChildOf>(slot).map(ChildOf::parent) else {
            continue;
        };
        if world.get::<DecorBaseSlot>(slot).is_none_or(|b| b.0 != s.id)
            || !visible(world, root)
            || world.get::<DecorIdentity>(root).is_none_or(|i| i.0 != s.id)
            || world
                .get::<DecorCurrentLod>(root)
                .is_none_or(|l| l.0 != s.lod)
        {
            continue;
        }
        let Some(&pose) = world.get::<DecorBodyPose>(root) else {
            continue;
        };
        if !valid_pose(pose) {
            continue;
        }
        all.push(Source {
            id: s.id,
            root,
            scene,
            pose,
            stem,
            anchors: table,mask,hd:bank.is_some(),
        });
    }
    all.sort_by(|a, b| {
        a.pose
            .origin
            .distance_squared(observer)
            .total_cmp(&b.pose.origin.distance_squared(observer))
            .then(a.id.cmp(&b.id))
    });
    let mut seen = BTreeSet::new();
    let mut duplicates = BTreeSet::new();
    for s in &all {
        if !seen.insert(s.id) {
            duplicates.insert(s.id);
        }
    }
    all.retain(|s| !duplicates.contains(&s.id));
    all.truncate(MAX_TREE_SOURCES);
    all.retain(|s| s.mask==0||ready_source(world, s, frame));
    Some(all)
}
fn stable_length(id: DecorId, index: u8) -> f32 {
    let DecorId::Vegetation(v) = id else {
        return anchors::ICE_LENGTH_MIN_M;
    };
    let mut x =
        v.0.wrapping_add(u64::from(index).wrapping_mul(0x9e3779b97f4a7c15))
            .wrapping_add(0xe281_1ce1_c1e5);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^= x >> 31;
    anchors::ICE_LENGTH_MIN_M
        + ((x >> 40) as f32 / (1u32 << 24) as f32) * anchors::ICE_LENGTH_SPAN_M
}
/// E342 detached authored cone witness. Real one-sided cone faces and the
/// exact axis sites used by the existing MIN coverage rule are exported
/// together. A future complete frost-area domain must use that same rule;
/// independent triangle weighting alone would not represent a retracting cone.
pub(crate) struct IcicleAreaSource {
    pub slot:u8,
    pub outer_rest_m:Vec<[Vec3;3]>,
    pub coverage_axis_m:[Vec3;AXIS_STEPS+1],
}

pub(crate) fn original_area_icicles(
    assets:&crate::global_object_frost::area::assets::OriginalAssetSource<'_>,
    terrain:&crate::terrain::ForestTerrain,
    plant:&crate::layout::VegetationAnchor,
    bank:Option<&VerifiedOwnerTreeBank>,
)->Result<Vec<IcicleAreaSource>,crate::global_object_frost::ObjectFrostError>{
    use crate::global_object_frost::ObjectFrostError as E;
    let path=crate::global_decor_render::nature_path(plant,DecorLod::Lod0);
    // Exact source bytes, not a guessed tree name, must match the selected
    // asset recipe. HD anchor table additionally requires the real bank token.
    let _=assets.read(&path)?;
    if let Some(bank)=bank {
        if !bank.matches_root(assets.asset_root())||!bank.unchanged_file(std::path::Path::new(&path)){
            return Err(E::AuthorityChanged);
        }
        let stem=crate::global_decor_render::nature_species(plant).stem;
        if bank.family(stem).is_some_and(|s|s.slots.iter().all(Option::is_none)){return Ok(Vec::new());}
    }
    let (_,slots,mask)=approved_path(&path,DecorLod::Lod0,bank).ok_or(E::MissingContactGeometry)?;
    let pose=DecorBodyPose::plant(plant,terrain).map_err(|_|E::InvalidPose)?;
    if !pose.scale.is_finite()||pose.scale.min_element()<=0.{return Err(E::InvalidPose);}
    let mesh=native_ice_mesh();
    let Some(VertexAttributeValues::Float32x3(positions))=mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else{return Err(E::InvalidGeometry)};
    let indices:Vec<_>=mesh.indices().ok_or(E::InvalidGeometry)?.iter().collect();
    if indices.len()%3!=0||indices.iter().any(|&i|i>=positions.len()){return Err(E::InvalidGeometry);}
    let mut result=Vec::new();
    for (i,slot) in slots.into_iter().enumerate(){
        if mask&(1<<i)==0{continue;}
        let a=slot.ok_or(E::MissingContactGeometry)?;
        let anchor=Vec3::new(a[0],a[1],a[2]); let length=stable_length(DecorId::Vegetation(plant.id),i as u8);
        let transform=anchors::hanging_transform(anchor,a[3],length,1.).compute_affine();
        let coverage_axis_m=std::array::from_fn(|j|(anchor-Vec3::Y*length*(j as f32/AXIS_STEPS as f32))*pose.scale);
        let mut outer_rest_m=Vec::new();
        for tri in indices.chunks_exact(3){
            let t=[tri[0],tri[1],tri[2]].map(|j|Vec3::from_array(positions[j]));
            // Base disk is embedded in the supported canopy, not another
            // exposed cone face.
            if t.iter().all(|v|v.y<=-0.5+1e-6){continue;}
            let world=t.map(|v|transform.transform_point3(v)*pose.scale);
            if world.iter().any(|v|!v.is_finite()){return Err(E::InvalidGeometry);}
            outer_rest_m.push(world);
        }
        if outer_rest_m.is_empty(){return Err(E::MissingContactGeometry);}
        result.push(IcicleAreaSource{slot:i as u8,outer_rest_m,coverage_axis_m});
    }
    Ok(result)
}
fn site(source: &Source, model: Vec3) -> ObjectFrostSite {
    let p = model * source.pose.scale;
    let d = p.as_dvec3();
    ObjectFrostSite {
        id: source.id,
        surface: ObjectSurface::VegetationSnow,
        model_point: model.as_dvec3(),
        object_point_m: p,
        body_point: source.pose.origin
            + source.pose.x * d.x
            + source.pose.y * d.y
            + source.pose.z * d.z,
    }
}
fn confirmed_fraction(
    source: &Source,
    ice: GlobalTreeIcicle,
    marks: &dyn ConfirmedObjectFrostRead,
) -> Option<f32> {
    // Read the immutable full cone axis (not a synthetic heat hit). Closely
    // spaced samples plus the measured radius are inside the actual cone
    // volume and cover a real surface hit at min .10m mark radius, even
    // after prior retraction. The same stable mark controls later revisit.
    let mut result = 1f32;
    for j in 0..=AXIS_STEPS {
        let p = ice.anchor_model - Vec3::Y * ice.full_length_model * (j as f32 / AXIS_STEPS as f32);
        result = result.min(marks.coverage_at(&site(source, p))?);
    }
    result.is_finite().then_some(result.clamp(0., 1.))
}
fn transform(source: &Source, model: GlobalTreeIcicle, frame: LocalFrame) -> Transform {
    let local = anchors::hanging_transform(
        model.anchor_model,
        model.radius_model,
        model.full_length_model,
        model.fraction.max(0.001),
    );
    source.pose.transform(frame).mul_transform(local)
}
fn hide_ice(world:&mut World,ice:&Ice)->bool {
    let Ok(mut e)=world.get_entity_mut(ice.entity)else{return false;};
    set_component_if_changed(&mut e,Visibility::Hidden);
    set_component_if_changed(&mut e,InheritedVisibility::HIDDEN);
    set_component_if_changed(&mut e,SceneContactTag::Ignore);
    true
}
fn publish(world: &mut World, source: &Source, ice: &Ice, frame: LocalFrame) -> bool {
    #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
    let _publish_span = bevy::log::info_span!("forest_vegetation_icicle_publish").entered();
    if source.mask&(1<<ice.model.index)==0 || (source.hd&&!ice.confirmed){return hide_ice(world,ice);}
    if world.get_entity(ice.entity).is_err() {
        return false;
    }
    let tr = transform(source, ice.model, frame);
    let shown = ice.model.fraction >= HIDDEN_FRACTION;
    {
        let mut e=world.entity_mut(ice.entity);
        set_component_if_changed(&mut e,ice.model);
        set_component_if_changed(&mut e,tr);
        set_component_if_changed(&mut e,GlobalTransform::from(tr));
        set_component_if_changed(&mut e,VegetationFrostAttachment {
            id: source.id,
            source_scene: source.scene,
            produced_frame: frame,
        });
        // Only a genuinely visible supported cone may become visible for the
        // existing active_geometry check. A settled hidden cone never toggles.
        if shown {
            set_component_if_changed(&mut e,Visibility::Inherited);
            set_component_if_changed(&mut e,InheritedVisibility::VISIBLE);
        }
    }
    if shown {
        if let Ok(Some(tag)) = frost_contact_tag(world, ice.entity, SnowCoverageMode::Opaque) {
            set_component_if_changed(&mut world.entity_mut(ice.entity),tag);
            return true;
        }
    }
    hide_ice(world,ice);
    !shown
}
// Exactly the existing generated cone geometry/contact owner, initialized
// from authoritative current marks. Stable slot indices are never compacted.
fn spawn_ice(world:&mut World,source:&Source,index:u8,a:[f32;4],frame:LocalFrame,
    marks:&dyn ConfirmedObjectFrostRead,mesh:&Handle<Mesh>,material:&Handle<StandardMaterial>)->Option<Ice>{
    let mut model=GlobalTreeIcicle{id:source.id,index,anchor_model:Vec3::new(a[0],a[1],a[2]),radius_model:a[3],full_length_model:stable_length(source.id,index),fraction:1.};
    let target=confirmed_fraction(source,model,marks)?;model.fraction=target;
    let tr=transform(source,model,frame);
    let bounds=Aabb::from_min_max(Vec3::new(-anchors::ICE_CONE_RADIUS_M,-0.5,-anchors::ICE_CONE_RADIUS_M),Vec3::new(anchors::ICE_CONE_RADIUS_M,0.5,anchors::ICE_CONE_RADIUS_M));
    // The native cone is generated once and never changed in place. All
    // animation is its entity transform, not the shared mesh positions.
    let proof=world.get_resource::<Assets<Mesh>>().and_then(|a|a.get(mesh))
        .and_then(|m|PublishedContactBounds::capture(mesh.id(),m,1,bounds));
    let entity=world.spawn((Name::new("E281 global measured canopy icicle"),model,Mesh3d(mesh.clone()),MeshMaterial3d(material.clone()),tr,
        GlobalTransform::from(tr),Visibility::Inherited,InheritedVisibility::VISIBLE,
        bounds,
        NotShadowCaster,VegetationFrostAttachment{id:source.id,source_scene:source.scene,produced_frame:frame})).id();
    if let Some(proof)=proof{world.entity_mut(entity).insert(proof);}
    let ice=Ice{entity,model,target,confirmed:true};
    if !publish(world,source,&ice,frame){world.despawn(entity);return None;}
    Some(ice)
}
impl GlobalVegetationIcicles {
    pub fn entity(&self, id: DecorId, index: u8) -> Option<Entity> {
        let tree=self.trees.get(&id)?;
        if index>=MAX_ICICLES_PER_TREE as u8||tree.source.mask&(1<<index)==0{return None;}
        tree.ice.iter().find(|i|i.model.index==index).map(|i|i.entity)
    }
    /// Read-only current E255 foliage proof. Only this real admitted tree
    /// source can certify every supported stable slot exactly retracted.
    /// Missing measured slots and pending/unknown targets never count as dry.
    pub(crate) fn original_foliage_clear(&self,world:&World,id:DecorId,scene:Entity,
        frame:LocalFrame,stamp:ObjectPresentationStamp)->bool {
        if self.revision!=Some(stamp)
            ||self.bank_identity!=world.get_resource::<VerifiedOwnerTreeBank>().map(|b|b.profile_tag()){return false;}
        let Some(tree)=self.trees.get(&id)else{return false;};
        if tree.source.scene!=scene||tree.ice.len()>MAX_ICICLES_PER_TREE
            ||tree.applied!=crate::global_object_frost::presentation_cache::native_rows(world,stamp)
                .as_ref().map_or(&self.versions,|v|&v.versions).get(&id).copied(){return false;}
        let mut seen=0u8;
        for ice in &tree.ice {
            let index=ice.model.index as usize;
            if index>=MAX_ICICLES_PER_TREE||seen&(1<<index)!=0{return false;}
            seen|=1<<index;
            if world.get::<Visibility>(ice.entity)!=Some(&Visibility::Hidden)
                ||world.get::<InheritedVisibility>(ice.entity).is_none_or(|v|v.get())
                ||world.get::<SceneContactTag>(ice.entity)!=Some(&SceneContactTag::Ignore){return false;}
            if tree.source.mask&(1<<index)!=0{
                // Slots absent at the current measured LOD are already
                // explicitly hidden; only actual supported slots need a
                // current published attachment and exact zero target.
                if !ice.confirmed||ice.target!=0.||ice.model.fraction!=0.
                    ||world.get::<GlobalTreeIcicle>(ice.entity)!=Some(&ice.model)
                    ||world.get::<VegetationFrostAttachment>(ice.entity)!=Some(&VegetationFrostAttachment{
                        id,source_scene:scene,produced_frame:frame}){return false;}
                let Some(mesh)=self.mesh.as_ref()else{return false;};
                if world.get::<Mesh3d>(ice.entity).is_none_or(|m|m.0.id()!=mesh.id())
                    ||world.get_resource::<Assets<Mesh>>().is_none_or(|a|a.get(mesh).is_none()){return false;}
            }
        }
        seen&tree.source.mask==tree.source.mask
    }
    pub fn invalidate_marks(&mut self) {
        self.revision = None;
        for tree in self.trees.values_mut() {
            tree.applied = None;
        }
    }
    fn remove(&mut self, world: &mut World, id: DecorId) -> usize {
        let Some(tree) = self.trees.remove(&id) else {
            return 0;
        };
        let n = tree.ice.len();
        for ice in tree.ice {
            if world.get_entity(ice.entity).is_ok() {
                world.despawn(ice.entity);
            }
        }
        n
    }
    pub fn clear(&mut self, world: &mut World) {
        let ids = self.trees.keys().copied().collect::<Vec<_>>();
        for id in ids {
            self.remove(world, id);
        }
        if let Some(h) = self.mesh.take() {
            if let Some(mut meshes) = world.get_resource_mut::<Assets<Mesh>>() {
                meshes.remove(h.id());
            }
        }
        if let Some(h) = self.material.take() {
            if let Some(mut mats) = world.get_resource_mut::<Assets<StandardMaterial>>() {
                mats.remove(h.id());
            }
        }
        self.revision = None;
        self.versions.clear();
        self.hd_sources.clear();
    }
    /// After existing decor activation and transform propagation (or explicit
    /// rebase synchronization), before actual contact picks. Never use as an
    /// authority tick: marks are immutable confirmed source only.
    pub fn sync(
        &mut self,
        world: &mut World,
        frame: LocalFrame,
        marks: &dyn ConfirmedObjectFrostRead,
        observer_body: DVec3,
        dt_s: f32,
    ) -> IcicleStats {
        #[cfg(all(feature="perf-chrome-trace", not(feature="shipping")))]
        let _sync_span = bevy::log::info_span!("forest_vegetation_icicle_sync").entered();
        let mut stats = IcicleStats::default();
        let bank=world.get_resource::<VerifiedOwnerTreeBank>().map(|b|b.profile_tag());
        if self.bank_identity!=bank{self.clear(world);self.bank_identity=bank;}
        if bank==Some(None){self.clear(world);return stats;}
        let Some(stamp) = marks.presentation_stamp() else {
            self.clear(world);
            return stats;
        };
        if self.revision.is_some_and(|previous| stamp.replaces(previous)) {
            self.clear(world);
        }
        let refresh_all = self.revision.is_none();
        let indexed=crate::global_object_frost::presentation_cache::native_rows(world,stamp);
        if self.revision != Some(stamp) {
            if indexed.is_none() && !crate::global_object_frost::presentation_cache::update_versions(
                marks, self.revision, stamp, &mut self.versions, |id|matches!(id,DecorId::Vegetation(_)),
            ) {
                self.clear(world);
                return stats;
            }
            self.revision = Some(stamp);
        }
        stats.authority_available = true;
        if !observer_body.is_finite()
            || !dt_s.is_finite()
            || dt_s < 0.
            || !world.contains_resource::<Assets<Mesh>>()
            || !world.contains_resource::<Assets<StandardMaterial>>()
        {
            self.clear(world);
            return stats;
        }
        let Some(current) = sources(world, frame, observer_body,&mut self.hd_sources) else {
            self.clear(world);
            return stats;
        };
        let wanted = current
            .iter()
            .map(|s| (s.id, (s.root, s.stem)))
            .collect::<BTreeMap<_, _>>();
        let stale = self
            .trees
            .iter()
            .filter(|(id, t)| {
                wanted.get(id) != Some(&(t.source.root, t.source.stem))
                    || t.ice.iter().any(|i| world.get_entity(i.entity).is_err())
            })
            .map(|(&id, _)| id)
            .collect::<Vec<_>>();
        for id in stale {
            stats.removed += self.remove(world, id);
        }
        if current.iter().any(|s|s.mask!=0) {
            if self.mesh.is_none() {
                self.mesh = Some(
                    world
                        .resource_mut::<Assets<Mesh>>()
                        .add(native_ice_mesh()),
                );
            }
            if self.material.is_none() {
                self.material = Some(
                    world
                        .resource_mut::<Assets<StandardMaterial>>()
                        .add(native_ice_material()),
                );
            }
        }
        for source in current {
            let version = indexed.as_ref().map_or(&self.versions,|v|&v.versions).get(&source.id).copied();
            if let Some(tree) = self.trees.get_mut(&source.id) {
                // Supported conifer LOD swaps retain identity/length/marks;
                // update source-scene witness and rebase before contact.
                let same_pose = tree.source.pose.origin == source.pose.origin
                    && tree.source.pose.scale == source.pose.scale
                    && tree.source.pose.x == source.pose.x
                    && tree.source.pose.y == source.pose.y
                    && tree.source.pose.z == source.pose.z;
                let dirty = refresh_all || !same_pose || tree.applied != version;
                let local=(!refresh_all && same_pose && tree.applied!=version).then(||
                    indexed.as_ref()?.changed_from(source.id,tree.applied)).flatten();
                let prior_mask=tree.source.mask;
                tree.source = source;
                for ice in &mut tree.ice {
                    let bit=1<<ice.model.index;
                    if source.mask&bit==0{hide_ice(world,ice);continue;}
                    let reappeared=prior_mask&bit==0;
                    // Coverage reads only the original full cone axis (in original
                    // object-space metres). Slot identity, pose/LOD, and a previously
                    // unconfirmed sample always force canonical revalidation.
                    let changed=dirty&&local.is_none_or(|c|{
                        let top=site(&source,ice.model.anchor_model).object_point_m;
                        let bottom=site(&source,ice.model.anchor_model-Vec3::Y*ice.model.full_length_model).object_point_m;
                        c.touches(top.min(bottom),top.max(bottom))
                    });
                    if changed||reappeared||!ice.confirmed {
                        if let Some(v) = confirmed_fraction(&source, ice.model, marks) {
                            ice.target = v;ice.confirmed=true;
                            // Same stable LOD0 anchor: on reappearance show its
                            // current canonical coverage, never stale growth.
                            if reappeared{ice.model.fraction=v;}
                        } else {
                            ice.target = 0.;ice.confirmed=false;
                        }
                    }
                    if source.hd&&!ice.confirmed{hide_ice(world,ice);stats.deferred+=1;continue;}
                    let old = ice.model.fraction;
                    let amount = dt_s.min(0.08) * THAW_RATE;
                    ice.model.fraction += (ice.target - old).clamp(-amount, amount);
                    if (ice.target - ice.model.fraction).abs() < 0.0001 {
                        ice.model.fraction = ice.target;
                    }
                    if !publish(world, &source, ice, frame) {
                        stats.deferred += 1;
                    }
                    if ice.model.fraction != old || dirty {
                        stats.updated += 1;
                    }
                }
                if dirty {
                    tree.applied = version;
                }
                // A far HD LOD can have no supported slots at first sight.
                // When a measured slot becomes supported later, spawn only
                // that stable index, while retaining already-owned hidden slots.
                if source.hd {
                    if let (Some(mesh),Some(material))=(&self.mesh,&self.material){
                        for (index,a) in source.anchors.iter().enumerate(){
                            let Some(a)=*a else{continue;};
                            if source.mask&(1<<index)==0||tree.ice.iter().any(|i|usize::from(i.model.index)==index){continue;}
                            if let Some(ice)=spawn_ice(world,&source,index as u8,a,frame,marks,mesh,material){tree.ice.push(ice);stats.built+=1;}else{stats.deferred+=1;}
                        }
                    }
                }
                continue;
            }
            let mut list=Vec::new();
            if let (Some(mesh),Some(material))=(&self.mesh,&self.material){
                for (index,a) in source.anchors.iter().enumerate(){
                    let Some(a)=*a else{continue;};
                    if source.mask&(1<<index)==0{continue;}
                    if let Some(ice)=spawn_ice(world,&source,index as u8,a,frame,marks,mesh,material){list.push(ice);stats.built+=1;}else{stats.deferred+=1;}
                }
            }
            // Legacy initial source keeps its original all-slots-or-none gate.
            // The HD sparse source can retry a missing measured slot next frame.
            if !source.hd&&list.len()!=source.mask.count_ones() as usize{
                for ice in list{world.despawn(ice.entity);stats.removed+=1;}continue;
            }
            self.trees.insert(
                source.id,
                Tree {
                    source,
                    ice: list,
                    applied: version,
                },
            );
        }
        stats.trees = self.trees.len();
        stats.resident = self.trees.values().map(|t| t.ice.len()).sum();
        stats
    }
}

#[cfg(test)]
mod pigment_tests {
    use super::*;

    #[test]
    fn native_pigment_changes_only_color_on_the_original_opaque_cone() {
        let original = Mesh::from(Cone::new(anchors::ICE_CONE_RADIUS_M, 1.));
        let painted = native_ice_mesh();
        for attribute in [
            Mesh::ATTRIBUTE_POSITION,
            Mesh::ATTRIBUTE_NORMAL,
            Mesh::ATTRIBUTE_UV_0,
        ] {
            assert_eq!(
                original.try_attribute(attribute).unwrap(),
                painted.try_attribute(attribute).unwrap()
            );
        }
        assert_eq!(
            original.try_indices_option().unwrap(),
            painted.try_indices_option().unwrap()
        );
        let VertexAttributeValues::Float32x3(positions) =
            painted.try_attribute(Mesh::ATTRIBUTE_POSITION).unwrap()
        else {
            panic!("original cone positions changed");
        };
        let VertexAttributeValues::Float32x4(colors) =
            painted.try_attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
        else {
            panic!("expected opaque linear vertex pigment");
        };
        assert_eq!(colors.len(), positions.len());
        for (p, c) in positions.iter().zip(colors) {
            assert_eq!(c[3], 1.);
            assert!(c.iter().all(|v| v.is_finite() && (0. ..=1.).contains(v)));
            let expected = if p[1] > 0. {
                Vec3::new(0.37, 0.61, 0.81)
            } else {
                Vec3::new(0.76, 0.88, 0.96)
            };
            assert!(Vec3::new(c[0], c[1], c[2]).distance(expected) < 1e-6);
        }
        let material = native_ice_material();
        assert_eq!(material.alpha_mode, AlphaMode::Opaque);
        assert_eq!(material.metallic, 0.);
        assert_eq!(material.specular_transmission, 0.);
        assert_eq!(material.diffuse_transmission, 0.);
        assert!(material.clearcoat > 0. && material.clearcoat < 0.30);
    }
}

#[cfg(test)]
mod hd_slot_tests {
    use super::*;
    #[test]
    fn original_paths_and_dense_slots_remain_unchanged(){
        let (_,slots,mask)=approved_path("forest/nature/conifers/pine_b_lod2.glb",DecorLod::Lod2,None).unwrap();
        assert_eq!(mask,7);assert_eq!(slots.iter().filter(|v|v.is_some()).count(),3);
        assert!(approved_path("forest/nature/trees/birch_a_lod1.glb",DecorLod::Lod1,None).is_none());
        assert!(approved_path("forest/nature/trees/dead_tree_lod0.glb",DecorLod::Lod0,None).is_none());
    }
}
