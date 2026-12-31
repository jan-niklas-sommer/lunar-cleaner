//! E255: bounded, read-only living-world presentation over E244 residency.
//! No second clock/weather, layout, frost/track mask, progress or economy.
//! Only exact original exposed foliage and explicitly cosmetic authored
//! nodes may move. Original GLBs, woody collision and contact tags are
//! unchanged; a real foliage blocker and its render transform stay identical.
use crate::{
    global_building_frost_deform::GlobalBuildingFrostDeform,
    global_frost_scene::cosmetics,
    global_object_frost::{ConfirmedObjectFrostRead,ObjectPresentationStamp,ObjectSurface,active_geometry},
    global_decor_render::{DecorBaseSlot, DecorCurrentLod, DecorIdentity, DecorPresence, DecorScene, nature_path,nature_species},
    global_decor_runtime::GlobalDecorRuntime,
    global_decor_stream::{DecorAnchor, DecorId},
    layout::{VegetationId, VegetationKind},
    preview_scene_contact::SceneContactTag,
    preview_story::VillagePresentation,
    preview_streaming_mesh::LocalFrame,
    thaw::FrostSurface,
};
use bevy::{animation::AnimationPlayer,asset::AssetId,camera::primitives::Aabb,gltf::{GltfMaterialName,GltfMeshName},math::DVec3,mesh::{PrimitiveTopology,VertexAttributeValues},prelude::*,world_serialization::{WorldAsset,WorldAssetRoot,WorldInstance,WorldInstanceSpawner}};
use std::{collections::{BTreeMap,BTreeSet,HashSet},path::Path};

// Same deterministic contact-bearing foliage set and pose at every playable
// graphics level. The former Balanced cap/strength is a bounded compromise
// between detailed wind and the cost of updating actual mesh contacts. Only
// genuinely cosmetic layers (authored smoke/pollen etc.) scale with quality.
const CONTACT_PLANTS: usize = 64;
const CONTACT_WIND_DETAIL: f64 = 0.90;
const MAX_BUILDINGS: usize = 8;
const MAX_NODES: usize = 512;
const MAX_MOVING_MESHES: usize = 24;
const MAX_CONTACTS: usize = 8;
const TAU: f64 = std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LivingNatureQuality {
    Disabled,
    Low,
    #[default]
    Balanced,
    High,
}
impl LivingNatureQuality {
    fn budgets(self) -> (usize, usize, f64) {
        match self {
            Self::Disabled => (0, 0, 0.),
            Self::Low => (CONTACT_PLANTS, 3, 0.72),
            Self::Balanced => (CONTACT_PLANTS, 5, 0.90),
            Self::High => (CONTACT_PLANTS, MAX_BUILDINGS, 1.),
        }
    }
}

/// External E176/E127-style weather input, expressed in the stable body
/// frame. No private accumulating clock; paused/reduced motion callers may
/// hold visual_time_s or set reduced_motion. Contacts must be accepted player
/// foot/tyre ground contacts, never camera positions or airborne predictions.
#[derive(Clone, Copy)]
pub struct LivingNatureInput<'a> {
    pub frame: LocalFrame,
    pub observer_body: DVec3,
    pub wind_body_mps: DVec3,
    pub visual_time_s: f64,
    pub contacts_body: &'a [DVec3],
    pub quality: LivingNatureQuality,
    pub reduced_motion: bool,
}
impl LivingNatureInput<'_> {
    fn valid(&self) -> bool {
        self.observer_body.is_finite()
            && self.observer_body.length_squared() > 0.
            && self.wind_body_mps.is_finite()
            && self.wind_body_mps.length_squared().is_finite()
            && self.visual_time_s.is_finite()
            && (0. ..=1e12).contains(&self.visual_time_s)
            && self.contacts_body.len() <= MAX_CONTACTS
            && self.contacts_body.iter().all(|p| p.is_finite() && p.length_squared().is_finite() && p.length_squared() > 0.)
    }
}

fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
fn phase(seed: u64, id: u64) -> f64 {
    (hash(seed ^ id) >> 11) as f64 / ((1u64 << 53) as f64) * TAU
}
fn smooth(x: f64) -> f64 {
    let v = x.clamp(0., 1.);
    v * v * (3. - 2. * v)
}
/// Shared spatial wind for foliage, cloth and externally owned weather
/// particles. External air vector determines average strength and direction;
/// smooth coherent gust bands vary across body metres and stable world seed.
pub fn wind_at(seed: u64, body: DVec3, input: &LivingNatureInput<'_>) -> DVec3 {
    if !input.valid() { return DVec3::ZERO; }
    wind_at_validated(seed, body, input)
}
// Global sync has already validated this same immutable input once. Avoid
// rechecking every foot/tyre contact for each foliage and smoke sample.
fn wind_at_validated(seed: u64, body: DVec3, input: &LivingNatureInput<'_>) -> DVec3 {
    let Some(up) = body.try_normalize() else { return DVec3::ZERO };
    let base = input.wind_body_mps - up * input.wind_body_mps.dot(up);
    let speed = base.length().min(24.);
    let Some(dir) = base.try_normalize() else { return DVec3::ZERO };
    // Two physical gust wavelengths, continuous across biome and LOD seams.
    let t = if input.reduced_motion { 0. } else { input.visual_time_s };
    let a = (body.dot(DVec3::new(0.071, 0.031, -0.058)) + 0.63*t + phase(seed, 1)).rem_euclid(TAU);
    let b = (body.dot(DVec3::new(-0.15, 0.083, 0.11)) - 0.91*t + phase(seed, 2)).rem_euclid(TAU);
    let variation = (0.95 + 0.19*a.sin() + 0.08*b.cos()).clamp(0.65, 1.25);
    (dir + up.cross(dir)*0.13*b.sin()).normalize_or_zero() * speed * variation
}

/// Adapt the existing E176 WeatherInput.wind_world_mps from one common
/// spatial wind sample at the observer/particle anchor, never camera-space
/// noise. E176 continues to own its bounded snow and atmosphere buffers.
pub fn local_wind_at(seed: u64, body: DVec3, input: &LivingNatureInput<'_>) -> Vec3 {
    input.frame.vector_to_local(wind_at(seed, body, input)).as_vec3()
}

/// E178 TrackPool::retain can call this on its authoritative body-space
/// contact position after a frost receipt; it does not allocate/paint tracks
/// or substitute for the existing support/continuity validation.
pub fn track_has_snow(frost: &FrostSurface, contact_body: DVec3) -> bool {
    contact_body.try_normalize()
        .and_then(|d| frost.frost_at(d))
        .is_some_and(|v| v != 0)
}

#[derive(Clone, Copy, Debug)]
pub struct LivingPlantSample {
    pub exposed: bool,
    pub wind_body_mps: DVec3,
    /// Stable local variation for the existing pigment/light owner; not a new
    /// plant, saved resource or progression milestone.
    pub variation: f32,
}
pub fn sample_plant(
    seed: u64, id: VegetationId, anchor: DVec3, direction: DVec3,
    frost: &FrostSurface, input: &LivingNatureInput<'_>,
) -> LivingPlantSample {
    LivingPlantSample {
        exposed: frost.frost_at(direction) == Some(0),
        wind_body_mps: wind_at(seed, anchor, input),
        variation: (phase(seed, id.0) / TAU) as f32,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LivingNatureStats {
    pub plants_considered: usize,
    pub buildings_considered: usize,
    pub moving_plants: usize,
    pub active_smoke_nodes: usize,
    pub skipped_noncosmetic: usize,
    pub suppressed_frost: usize,
}

#[derive(Clone, Copy)]
enum Motion {
    Plant { tree: bool, flexibility: f64 },
    Smoke(u8),
}
struct PlantPart {
    entity:Entity,parent:Entity,parent_index:Option<usize>,children:Vec<Entity>,local:Transform,
    mesh:Option<AssetId<Mesh>>,tag:Option<SceneContactTag>,
}
struct PlantBranch {
    id:DecorId,root:Entity,slot:Entity,ground:Entity,
    scene_asset:AssetId<WorldAsset>,path:String,lod:crate::global_decor_stream::DecorLod,
    rig:PlantRig,parts:Vec<PlantPart>,
    // Parent-before-child order is fixed by the verified branch traversal.
    // Reuse a dense buffer for both prior and proposed global poses.
    poses: Vec<(GlobalTransform,GlobalTransform)>,
}
// Exact shipped old-bank art/vegetation GLB headers. Each of these seven
// nonwoody sources has Ground -> one named original mesh node, not Laub/Holz.
// All variants use identity node transforms and these exact Mesh0 primitives.
// This is never permission to rotate an old-bank whole TREE/shrub trunk.
#[derive(Clone,Copy)]
struct LegacyPrimitive {name:&'static str,vertices:[usize;3],indices:[usize;3]}
const fn primitive(name:&'static str,vertices:[usize;3],indices:[usize;3])->LegacyPrimitive{
    LegacyPrimitive{name,vertices,indices}
}
#[derive(Clone,Copy)]
struct LegacyPlant {stem:&'static str,node:&'static str,parts:&'static [LegacyPrimitive]}
const LEGACY_PLANTS:[LegacyPlant;7]=[
    LegacyPlant{stem:"groundcover/models/grass_a",node:"grass_a",parts:&[
        primitive("grass_deep",[459,228,104],[918,360,144]),primitive("grass_jade",[459,228,104],[918,360,144]),
        primitive("grass_tip",[289,204,136],[612,432,288])]},
    LegacyPlant{stem:"groundcover/models/grass_sparse",node:"grass_sparse",parts:&[
        primitive("sparse_dark",[133,65,52],[210,90,72]),primitive("sparse_light",[133,65,52],[210,90,72]),
        primitive("sparse_tip",[119,85,68],[252,180,144])]},
    LegacyPlant{stem:"groundcover/models/dry_tuft",node:"dry_tuft",parts:&[
        primitive("dry_base",[165,99,65],[318,162,102]),primitive("dry_gold",[152,86,60],[264,126,90]),
        primitive("dry_pale",[119,85,51],[252,180,108]),primitive("dry_seed",[25,21,21],[90,36,36])]},
    LegacyPlant{stem:"groundcover/models/coastal_reed",node:"coastal_reed",parts:&[
        primitive("reed_stem",[210,141,78],[504,270,132]),primitive("reed_head",[75,63,42],[270,108,72]),
        primitive("reed_top",[57,63,42],[162,108,72]),primitive("reed_green",[114,39,26],[180,54,36]),
        primitive("reed_tips",[102,51,34],[216,108,72])]},
    LegacyPlant{stem:"groundcover/models/marsh_plant_low_a",node:"marsh_plant_low_a",parts:&[
        primitive("marsh_base",[336,159,78],[810,306,132]),primitive("marsh_seed",[75,63,42],[270,108,72]),
        primitive("marsh_tip",[195,114,76],[486,216,168]),primitive("marsh_leaf",[234,57,26],[486,90,36])]},
    LegacyPlant{stem:"shrub-flower/fern",node:"fern",parts:&[
        primitive("fern_dark",[2304,768,384],[2304,768,384]),primitive("fern_lime",[3312,1920,720],[3312,1920,720]),
        primitive("fern_mid",[5328,3072,1008],[5328,3072,1008]),primitive("stem",[1980,1676,1328],[2016,1680,1344]),
        primitive("twig",[66,42,34],[84,60,48])]},
    LegacyPlant{stem:"shrub-flower/plant_flowering",node:"plant_flowering",parts:&[
        primitive("calyx",[432,324,268],[432,324,270]),primitive("leaf_dark",[430,216,96],[432,216,96]),
        primitive("leaf_mid",[432,216,96],[432,216,96]),primitive("leaf_sage",[430,216,96],[432,216,96]),
        primitive("leaf_tip",[432,216,48],[432,216,48]),primitive("petal_coral",[480,360,192],[480,360,192]),
        primitive("petal_cream",[478,360,192],[480,360,192]),primitive("petal_lilac",[480,360,192],[480,360,192]),
        primitive("pollen",[432,322,270],[432,324,270]),primitive("stem",[436,315,230],[462,330,264])]},
];
#[derive(Clone,Copy)]
enum PlantRig {Split,Legacy(LegacyPlant)}
impl PlantRig {
    fn node(self)->&'static str{match self{Self::Split=>"Laub",Self::Legacy(s)=>s.node}}
    fn mesh(self)->&'static str{match self{Self::Split=>"Art / Laub",Self::Legacy(s)=>s.node}}
}
fn legacy_plant(anchor:&crate::layout::VegetationAnchor,tree:bool)->Option<LegacyPlant>{
    if tree{return None;}
    LEGACY_PLANTS.iter().copied().find(|s|s.stem==nature_species(anchor).stem)
}
struct Node {
    entity: Entity,
    motion: Motion,
    rest: Transform,
    last: Transform,
    rest_visibility: Option<Visibility>,
    last_visibility: Option<Visibility>,
    plant:Option<PlantBranch>,
}
struct Binding {
    scene: Entity,
    nodes: Vec<Node>,
}
/// Current, nonpersistent E255 audio handoff. It records only the nearby
/// original foliage that passed this same sync's full current frost/scene and
/// original visible leaf geometry witnesses, not predicted thaw coverage.
#[derive(Resource, Clone, Copy, Debug)]
pub struct ReleasedForestRead {
    pub seed:u64,
    pub marks:ObjectPresentationStamp,
    pub frame:LocalFrame,
    pub observer:DVec3,
    pub anchor:DVec3,
    pub distance_m:f32,
    pub release:f32,
    pub visual_time_s:f64,
    pub sampled_at_s:f64,
}

/// One original split-crown source for the native bounded fauna presenter.
/// The already existing full frost/geometry eligibility and accepted wind
/// pose produced this record; it is never a new mark/heat or fauna owner.
#[derive(Resource,Debug)]
pub struct ReleasedCrownRead{
    pub seed:u64,pub id:DecorId,pub root:Entity,pub scene:Entity,pub lod:crate::global_decor_stream::DecorLod,
    pub ground_direction:DVec3,pub crown_top_body:DVec3,pub marks:ObjectPresentationStamp,
    pub frame:LocalFrame,pub observer:DVec3,pub visual_time_s:f64,pub sampled_at_s:f64,
    pub age:f64,pub elapsed:f64,pub scale:f32,
    slot:Entity,ground:Entity,branch:Entity,source:AssetId<WorldAsset>,path:String,
    branch_local:Transform,branch_global:GlobalTransform,meshes:Vec<CrownPrimitive>,
}
#[derive(Debug)]
struct CrownPrimitive{geometry:crate::global_object_frost::ActiveObjectGeometry,mesh:AssetId<Mesh>,bounds:Aabb,pose:GlobalTransform}
impl ReleasedCrownRead{
    /// Late read at the same owner stamp. Every proof belongs to the exact
    /// original visible split Laub branch and current loaded local AABB;
    /// an absent/replaced/hidden primitive or changed actual pose is not an
    /// eligible crown. No actual vertex/ray scan here or in construction.
    pub fn current(&self,world:&World)->bool{
        let Some(mark)=world.get::<DecorScene>(self.scene)else{return false;};
        if mark.id!=self.id||mark.lod!=self.lod||mark.frost||!matches!(self.id,DecorId::Vegetation(_))
            ||world.get::<DecorIdentity>(self.root).is_none_or(|v|v.0!=self.id)
            ||world.get::<DecorCurrentLod>(self.root).is_none_or(|v|v.0!=self.lod)
            ||world.get::<DecorBaseSlot>(self.slot).is_none_or(|v|v.0!=self.id)
            ||world.get::<ChildOf>(self.scene).is_none_or(|v|v.parent()!=self.slot)
            ||world.get::<ChildOf>(self.slot).is_none_or(|v|v.parent()!=self.root)
            ||original_scene_asset(world,self.scene,&self.path)!=Some(self.source)
            ||world.get::<ChildOf>(self.branch).is_none_or(|v|v.parent()!=self.ground)
            ||!named(world,self.ground,"Ground")||!named(world,self.branch,"Laub")
            ||world.get::<Transform>(self.branch)!=Some(&self.branch_local)
            ||world.get::<GlobalTransform>(self.branch)!=Some(&self.branch_global)
            ||![self.root,self.slot,self.scene,self.ground,self.branch].into_iter().all(|e|visibly_current(world,e))
            ||self.meshes.is_empty()||self.meshes.len()>MAX_MOVING_MESHES{return false;}
        let pair=children(world,self.ground);
        if pair.len()!=2||!pair.contains(&self.branch)||!pair.iter().any(|&e|e!=self.branch&&named(world,e,"Holz")){return false;}
        let Some(nodes)=descendants(world,self.branch)else{return false;};
        let mut count=0;
        for mesh in nodes.into_iter().filter(|&e|world.get::<Mesh3d>(e).is_some()){
            count+=1;
            let Some(proof)=self.meshes.iter().find(|p|p.geometry.mesh==mesh)else{return false;};
            if !visibly_current(world,mesh)||active_geometry(world,mesh).ok()!=Some(proof.geometry)
                ||original_leaf_mesh(world,mesh,&self.path,PlantRig::Split,self.lod)!=Some(proof.mesh)
                ||world.get::<Aabb>(mesh)!=Some(&proof.bounds)||world.get::<GlobalTransform>(mesh)!=Some(&proof.pose){return false;}
        }
        count==self.meshes.len()
    }
}
// One sparse deterministic visit in the very same weather visual phase.
// Nearest actual eligible source is selected BEFORE visiting, not a scan of
// windows until one happens to light up every rendered frame.
fn crown_visit(seed:u64,id:DecorId,t:f64)->Option<(f64,f64,f32)>{
    let DecorId::Vegetation(id)=id else{return None;};
    let h=|salt|phase(seed,id.0^salt)/TAU;
    let period=23.+12.*h(0x71d2_2550);
    let duration=2.8+0.9*h(0x71d2_2551);
    let elapsed=(t+period*h(0x71d2_2552)).rem_euclid(period);
    if elapsed>=duration{return None;}
    let age=elapsed/duration;let scale=(smooth(age/0.14)*smooth((1.-age)/0.17))as f32;
    (scale>0.04).then_some((age,elapsed,scale))
}
fn crown_read(world:&World,seed:u64,scene:Entity,node:&Node,dir:DVec3,marks:ObjectPresentationStamp,
    input:LivingNatureInput<'_>,sampled_at_s:f64)->Option<ReleasedCrownRead>{
    let plant=node.plant.as_ref()?;
    if !matches!(plant.rig,PlantRig::Split)||!matches!(node.motion,Motion::Plant{tree:true,..})
        ||input.quality!=LivingNatureQuality::High||input.reduced_motion{return None;}
    let (age,elapsed,scale)=crown_visit(seed,plant.id,input.visual_time_s)?;
    let radial=dir.try_normalize()?;
    let east=radial.cross(if radial.dot(DVec3::Y).abs()>0.9{DVec3::Z}else{DVec3::Y}).try_normalize()?;
    let north=radial.cross(east).try_normalize()?;
    let axes=[input.frame.vector_to_local(east),input.frame.vector_to_local(north),input.frame.vector_to_local(radial)];
    let mut lo=[f64::INFINITY;3];let mut hi=[f64::NEG_INFINITY;3];
    let mut meshes=Vec::new();
    for part in plant.parts.iter().filter(|p|p.mesh.is_some()){
        if meshes.len()>=MAX_MOVING_MESHES||!visibly_current(world,part.entity){return None;}
        let mesh=part.mesh?;let g=active_geometry(world,part.entity).ok()?;
        if g.id!=plant.id||g.scene!=scene||g.root!=plant.root||g.slot!=plant.slot||g.lod!=plant.lod||g.surface!=ObjectSurface::VegetationSource
            ||original_leaf_mesh(world,part.entity,&plant.path,plant.rig,plant.lod)!=Some(mesh){return None;}
        let bounds=*world.get::<Aabb>(part.entity)?;let pose=*world.get::<GlobalTransform>(part.entity)?;
        let center=Vec3::from(bounds.center);let half=Vec3::from(bounds.half_extents);
        if !center.is_finite()||!half.is_finite()||half.min_element()<0.||!pose.affine().is_finite(){return None;}
        // Bounded support of the *actual* local AABB after its actual live
        // affine transform. Exact extrema of all eight corners along each
        // body-stable axis by a support sum, not a mesh vertex traversal.
        let c=pose.transform_point(center).as_dvec3();let affine=pose.affine();
        let edges=[Vec3::from(affine.matrix3.x_axis).as_dvec3()*f64::from(half.x),
            Vec3::from(affine.matrix3.y_axis).as_dvec3()*f64::from(half.y),Vec3::from(affine.matrix3.z_axis).as_dvec3()*f64::from(half.z)];
        for k in 0..3{
            let at=c.dot(axes[k]);let extent=edges.iter().map(|edge|edge.dot(axes[k]).abs()).sum::<f64>();
            if !at.is_finite()||!extent.is_finite(){return None;}
            lo[k]=lo[k].min(at-extent);hi[k]=hi[k].max(at+extent);
        }
        meshes.push(CrownPrimitive{geometry:g,mesh,bounds,pose});
    }
    if meshes.is_empty()||hi.into_iter().zip(lo).any(|(hi,lo)|!hi.is_finite()||!lo.is_finite()||hi<lo||hi-lo>42.){return None;}
    // Top of the conservative union over the real current exposed crown,
    // not a guessed tree height or arbitrary trunk/camera-relative point.
    let top_local=axes[0]*(0.5*(lo[0]+hi[0]))+axes[1]*(0.5*(lo[1]+hi[1]))+axes[2]*hi[2];
    let crown_top_body=input.frame.local_to_body(top_local);
    if !crown_top_body.is_finite()||crown_top_body.distance(input.observer_body)>20.{return None;}
    Some(ReleasedCrownRead{seed,id:plant.id,root:plant.root,scene,lod:plant.lod,ground_direction:radial,crown_top_body,
        marks,frame:input.frame,observer:input.observer_body,visual_time_s:input.visual_time_s,sampled_at_s,age,elapsed,scale,
        slot:plant.slot,ground:plant.ground,branch:node.entity,source:plant.scene_asset,path:plant.path.clone(),
        branch_local:*world.get::<Transform>(node.entity)?,branch_global:*world.get::<GlobalTransform>(node.entity)?,meshes})
}

/// The native existing audio owner consumes the read after this very sync.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LivingNatureReady;

#[derive(Resource)]
pub struct GlobalLivingNature {
    seed: u64,
    bindings: BTreeMap<DecorId, Binding>,
    animation_scan: AnimationScan,
}

#[derive(Default)]
struct AnimationScan { pending: Vec<Entity>, seen: HashSet<Entity> }
impl AnimationScan {
    // Same malformed/cycle/work/active-player rejection as descendants +
    // has_animation. No materialized node list and no per-binding allocation
    // after the scratch capacity is warm. Early rejection needs no more work.
    fn invalid_or_animated(&mut self, world:&World, root:Entity)->bool {
        self.pending.clear(); self.seen.clear(); self.pending.push(root);
        while let Some(entity)=self.pending.pop() {
            if world.get_entity(entity).is_err()||!self.seen.insert(entity)||self.seen.len()>MAX_NODES
                ||world.get::<AnimationPlayer>(entity).is_some_and(|p|p.playing_animations().next().is_some()) { return true; }
            if let Some(children)=world.get::<Children>(entity) { self.pending.extend(children.iter()); }
        }
        false
    }
}

fn descendants(world: &World, root: Entity) -> Option<Vec<Entity>> {
    let mut stack = vec![root];
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    while let Some(entity) = stack.pop() {
        if world.get_entity(entity).is_err() || !seen.insert(entity) || seen.len() > MAX_NODES {
            return None;
        }
        out.push(entity);
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter());
        }
    }
    Some(out)
}

/// A missing tag is not permission. Only a subtree whose actual mesh
/// descendants ALL explicitly opt out of scene contacts can move or hide.
/// Never promote a source primitive to Ignore in this module.
fn cosmetic_only(world: &World, root: Entity) -> bool {
    let Some(nodes) = descendants(world, root) else { return false };
    let mut count = 0;
    for entity in nodes {
        if world.get::<Mesh3d>(entity).is_some() {
            count += 1;
            if count > MAX_MOVING_MESHES || world.get::<SceneContactTag>(entity) != Some(&SceneContactTag::Ignore) {
                return false;
            }
        }
    }
    count > 0
}

// Actual live scene containers have explicit Visibility and propagated
// InheritedVisibility. Missing propagation is not a cosmetic-motion permit.
fn visibly_current(world: &World, entity: Entity) -> bool {
    world.get::<Visibility>(entity).is_some_and(|v| *v != Visibility::Hidden)
        && world.get::<InheritedVisibility>(entity).is_some_and(|v| v.get())
}

fn scene_is_current(world: &World, id: DecorId, p: DecorPresence) -> Option<Entity> {
    let scene = p.active_main?;
    let lod = p.visible?;
    let mark = world.get::<DecorScene>(scene)?;
    if mark.id != id || mark.lod != lod || mark.frost
        || world.get::<DecorIdentity>(p.root)?.0 != id
        || world.get::<DecorCurrentLod>(p.root)?.0 != lod
        || !visibly_current(world, scene) || !visibly_current(world, p.root)
    {
        return None;
    }
    let slot = world.get::<ChildOf>(scene)?.parent();
    if world.get::<DecorBaseSlot>(slot)?.0 != id
        || world.get::<ChildOf>(slot)?.parent() != p.root
        || !visibly_current(world, slot)
    {
        return None;
    }
    Some(scene)
}

fn restore(world: &mut World, scene: Entity, node: &mut Node) {
    if node.plant.is_some(){
        // Hidden old LODs may restore their still-owned exact branch too;
        // never change a replaced/foreign hierarchy or a changed local pose.
        let rest=node.rest;
        let _=publish_plant_pose(world,scene,node,rest,false);
        return;
    }
    let smoke = matches!(node.motion, Motion::Smoke(_));
    // Hide only the still proven original node. If the scene/source was
    // replaced, never write either field on its foreign replacement.
    if smoke && !cosmetics::hide_smoke_if_owned(world,scene,node.entity) { return; }
    // If another legitimate owner edited a field, don't overwrite its work.
    if world.get::<Transform>(node.entity) == Some(&node.last) {
        if let Some(mut transform) = world.get_mut::<Transform>(node.entity) {
            *transform = node.rest;
        }
    }
    if smoke {
        // Restore the exact previous local pose only as above, and refresh
        // its original hidden render subtree after normal propagation.
        // hide_smoke_if_owned already hid both propagated entities even if
        // an invalid/changed pose prevents this optional transform refresh.
        let _=cosmetics::publish_smoke_pose(world,scene,node.entity);
        return;
    }
    if let Some(initial) = node.rest_visibility {
        if world.get::<Visibility>(node.entity).copied() == node.last_visibility {
            if let Some(mut visibility) = world.get_mut::<Visibility>(node.entity) {
                *visibility = initial;
            }
        }
    }
}
fn restore_binding(world: &mut World, binding: Binding) {
    for mut node in binding.nodes {
        restore(world, binding.scene, &mut node);
    }
}

fn flexible_kind(anchor: &crate::layout::VegetationAnchor) -> Option<(bool, f64)> {
    let stem = nature_species(anchor).stem;
    match anchor.kind {
        VegetationKind::Conifer | VegetationKind::Broadleaf | VegetationKind::Birch => Some((true, 0.012)),
        VegetationKind::Meadow | VegetationKind::FlowerMeadow | VegetationKind::Tundra | VegetationKind::Arid
            if stem.ends_with("/grass_a") || stem.ends_with("/grass_sparse") || stem.ends_with("/dry_tuft") => Some((false, 0.12)),
        VegetationKind::FlowerMeadow if stem.ends_with("/plant_flowering") => Some((false, 0.065)),
        VegetationKind::ShorePlant => Some((false, 0.086)),
        VegetationKind::Understory if stem.ends_with("/fern") || stem.ends_with("/plant_flowering") => Some((false, 0.065)),
        _ => None,
    }
}

fn has_animation(world: &World, nodes: &[Entity]) -> bool {
    nodes.iter().any(|e| world.get::<AnimationPlayer>(*e)
        .is_some_and(|p| p.playing_animations().next().is_some()))
}
fn children(world:&World,e:Entity)->Vec<Entity>{
    world.get::<Children>(e).map_or_else(Vec::new,|c|c.iter().collect())
}
fn children_match(world:&World,e:Entity,expected:&[Entity])->bool {
    match world.get::<Children>(e) {
        Some(children)=>children.len()==expected.len()&&children.iter().eq(expected.iter().copied()),
        None=>expected.is_empty(),
    }
}
fn named(world:&World,e:Entity,name:&str)->bool{
    world.get::<Name>(e).is_some_and(|n|n.as_str()==name)
}
fn original_scene_asset(world:&World,scene:Entity,path:&str)->Option<AssetId<WorldAsset>>{
    let handle=&world.get::<WorldAssetRoot>(scene)?.0;
    let asset_path=handle.path()?;
    if asset_path.source().as_str().is_some()||asset_path.path()!=Path::new(path)||asset_path.label()!=Some("Scene0")
        ||!world.get_resource::<AssetServer>()?.is_loaded_with_dependencies(handle.id())
        ||!world.get_resource::<WorldInstanceSpawner>()?.instance_is_ready(**world.get::<WorldInstance>(scene)?)
    {return None;}
    Some(handle.id())
}
fn original_leaf_mesh(world:&World,entity:Entity,path:&str,rig:PlantRig,
    lod:crate::global_decor_stream::DecorLod)->Option<AssetId<Mesh>>{
    let handle=&world.get::<Mesh3d>(entity)?.0;
    let actual=world.get_resource::<AssetServer>()?.get_path(handle.id())?;
    let label=actual.label()?;
    if actual.source().as_str().is_some()||actual.path()!=Path::new(path)
        ||!label.starts_with("Mesh")||!label.contains("/Primitive")
        ||world.get::<GltfMeshName>(entity).is_none_or(|m|m.0!=rig.mesh()){return None;}
    let mesh=world.get_resource::<Assets<Mesh>>()?.get(handle)?;
    if let PlantRig::Legacy(s)=rig{
        let index=label.strip_prefix("Mesh0/Primitive")?.parse::<usize>().ok()?;
        let source=s.parts.get(index)?;
        let l=match lod {crate::global_decor_stream::DecorLod::Lod0=>0,
            crate::global_decor_stream::DecorLod::Lod1=>1,crate::global_decor_stream::DecorLod::Lod2=>2};
        let VertexAttributeValues::Float32x3(p)=mesh.try_attribute(Mesh::ATTRIBUTE_POSITION).ok()? else{return None;};
        if mesh.primitive_topology()!=PrimitiveTopology::TriangleList||p.len()!=source.vertices[l]
            ||mesh.try_indices().ok()?.len()!=source.indices[l]
            ||world.get::<GltfMaterialName>(entity).is_none_or(|m|m.0!=source.name){return None;}
    }
    Some(handle.id())
}
fn valid_local(p:Transform)->bool{
    p.translation.is_finite()&&p.rotation.is_finite()&&p.scale.is_finite()&&p.scale.min_element()>0.
}
/// Real approved HD split foliage or the exact old-bank nonwoody source.
/// Never rotate Ground itself or an old monolithic tree/shrub/trunk.
fn plant_branch(world:&World,scene:Entity,branch:Entity,anchor:&crate::layout::VegetationAnchor,tree:bool,rig:PlantRig)->Option<PlantBranch>{
    let mark=*world.get::<DecorScene>(scene)?;
    let id=DecorId::Vegetation(anchor.id);
    if mark.id!=id||mark.frost||!named(world,branch,rig.node()){return None;}
    let slot=world.get::<ChildOf>(scene)?.parent();
    let root=world.get::<ChildOf>(slot)?.parent();
    if world.get::<DecorBaseSlot>(slot)?.0!=id||world.get::<DecorIdentity>(root)?.0!=id
        ||world.get::<DecorCurrentLod>(root)?.0!=mark.lod{return None;}
    let path=nature_path(anchor,mark.lod);
    let scene_asset=original_scene_asset(world,scene,&path)?;
    let ground=world.get::<ChildOf>(branch)?.parent();
    if !named(world,ground,"Ground")||world.get::<Mesh3d>(ground).is_some(){return None;}
    // Require Ground to belong to this exact active scene, never a similarly
    // named child nested under another GLB or another owner's woody branch.
    let mut at=ground;
    for _ in 0..16{
        if at==scene{break;}
        if world.get::<Mesh3d>(at).is_some()||world.get::<DecorScene>(at).is_some(){return None;}
        at=world.get::<ChildOf>(at)?.parent();
    }
    if at!=scene{return None;}
    let pair=children(world,ground);
    match rig{
        PlantRig::Split=>{
            if pair.len()!=2||!pair.contains(&branch){return None;}
            let wood=*pair.iter().find(|&&e|named(world,e,"Holz"))?;
            if wood==branch{return None;}
            if !tree&&descendants(world,wood)?.into_iter().any(|e|world.get::<Mesh3d>(e).is_some()){return None;}
        },
        PlantRig::Legacy(s)=>{
            if tree||legacy_plant(anchor,tree).is_none_or(|p|p.stem!=s.stem)
                ||pair.len()!=1||!pair.contains(&branch)
                ||world.get::<Transform>(branch)!=Some(&Transform::IDENTITY)
                ||world.get::<Transform>(ground)!=Some(&Transform::IDENTITY){return None;}
        },
    }
    let mut parts=Vec::new();let mut part_indices=BTreeMap::new();let mut mesh_count=0usize;let mut unique=BTreeSet::new();
    for entity in descendants(world,branch)?{
        if entity!=branch&&(named(world,entity,"Holz")||named(world,entity,"Ground")||named(world,entity,"Laub")){return None;}
        let local=*world.get::<Transform>(entity)?;
        if !valid_local(local)||!world.get::<GlobalTransform>(entity)?.affine().is_finite()
            ||(matches!(rig,PlantRig::Legacy(_))&&local!=Transform::IDENTITY){return None;}
        let mesh=if world.get::<Mesh3d>(entity).is_some(){
            let mesh=original_leaf_mesh(world,entity,&path,rig,mark.lod)?;
            if matches!(rig,PlantRig::Legacy(_))&&!unique.insert(mesh){return None;}
            let geo=active_geometry(world,entity).ok()?;
            if geo.id!=id||geo.root!=root||geo.scene!=scene||geo.lod!=mark.lod||geo.surface!=ObjectSurface::VegetationSource
                ||!matches!(world.get::<SceneContactTag>(entity),Some(SceneContactTag::SolidBlocker|SceneContactTag::Ignore))
            {return None;}
            mesh_count+=1;if mesh_count>MAX_MOVING_MESHES{return None;}
            Some(mesh)
        }else{None};
        let parent=world.get::<ChildOf>(entity)?.parent();
        let parent_index=if entity==branch{None}else{Some(*part_indices.get(&parent)?)};
        part_indices.insert(entity,parts.len());
        parts.push(PlantPart{entity,parent,parent_index,children:children(world,entity),
            local,mesh,tag:world.get::<SceneContactTag>(entity).copied()});
    }
    if let PlantRig::Legacy(s)=rig{
        if mesh_count!=s.parts.len(){return None;}
    }
    let poses=Vec::with_capacity(parts.len());
    (mesh_count>0).then_some(PlantBranch{id,root,slot,ground,scene_asset,path,lod:mark.lod,rig,parts,poses})
}
fn same_global(a:GlobalTransform,b:GlobalTransform)->bool{
    let a=a.affine();let b=b.affine();
    let d=a.matrix3-b.matrix3;
    a.is_finite()&&b.is_finite()&&a.translation.distance_squared(b.translation)<=1e-6
        &&d.x_axis.abs().max_element()<=1e-5&&d.y_axis.abs().max_element()<=1e-5&&d.z_axis.abs().max_element()<=1e-5
}
fn branch_pose_pair(parent:(GlobalTransform,GlobalTransform), old_local:Transform,
    new_local:Transform, unchanged:bool)->(GlobalTransform,GlobalTransform) {
    let before=parent.0.mul_transform(old_local);
    let after=if unchanged {before}else{parent.1.mul_transform(new_local)};
    (before,after)
}

/// Preflight the complete same original foliage branch before writing *any*
/// local/global pose. The same actual Mesh3d and SolidBlocker are moved
/// together; the authoritative woody collision subtree is never touched.
/// Restoration uses the same witness, even if an old LOD is now hidden.
fn publish_plant_pose(world:&mut World,scene:Entity,node:&mut Node,proposed:Transform,current:bool)->bool{
    let entity=node.entity;
    let last=node.last;
    let last_visibility=node.last_visibility;
    let Some(plant)=node.plant.as_mut() else { return false; };
    let prepared=(||->Option<()> {
        let mark=world.get::<DecorScene>(scene)?;
        if mark.id!=plant.id||mark.lod!=plant.lod||mark.frost
            ||world.get::<ChildOf>(scene)?.parent()!=plant.slot||world.get::<ChildOf>(plant.slot)?.parent()!=plant.root
            ||world.get::<DecorBaseSlot>(plant.slot)?.0!=plant.id||world.get::<DecorIdentity>(plant.root)?.0!=plant.id
            ||original_scene_asset(world,scene,&plant.path)?!=plant.scene_asset
            ||world.get::<ChildOf>(entity)?.parent()!=plant.ground||!named(world,entity,plant.rig.node())
            ||!named(world,plant.ground,"Ground")||world.get::<Transform>(entity)!=Some(&last)
            ||world.get::<Visibility>(entity).copied()!=last_visibility||!valid_local(proposed)
            ||(current&&(world.get::<DecorCurrentLod>(plant.root)?.0!=plant.lod
                ||!visibly_current(world,scene)||!visibly_current(world,plant.root)||!visibly_current(world,entity)))
        {return None;}
        if matches!(plant.rig,PlantRig::Legacy(_))&&
            (!children_match(world,plant.ground,&[entity])
            ||world.get::<Transform>(plant.ground)!=Some(&Transform::IDENTITY)){return None;}
        let root_parent=*world.get::<GlobalTransform>(plant.ground)?;
        plant.poses.clear();
        let unchanged=proposed==last;
        for part in &plant.parts{
            let local=*world.get::<Transform>(part.entity)?;
            let is_root=part.entity==entity;
            if world.get::<ChildOf>(part.entity)?.parent()!=part.parent||!children_match(world,part.entity,&part.children)
                ||world.get::<SceneContactTag>(part.entity).copied()!=part.tag||!valid_local(local)
                ||(!is_root&&local!=part.local)
                ||world.get::<Mesh3d>(part.entity).map(|m|m.0.id())!=part.mesh
                ||part.mesh.is_some_and(|id|original_leaf_mesh(world,part.entity,&plant.path,plant.rig,plant.lod)!=Some(id)){return None;}
            let parent=if is_root{(root_parent,root_parent)}
                else{*plant.poses.get(part.parent_index?)?};
            let (before,after)=branch_pose_pair(parent,local,if is_root{proposed}else{local},unchanged);
            if !same_global(*world.get::<GlobalTransform>(part.entity)?,before)||!after.affine().is_finite(){return None;}
            plant.poses.push((before,after));
        }
        (!plant.poses.is_empty()).then_some(())
    })();
    if prepared.is_none(){return false;}
    // All original witnesses are checked every call, even at a held rest pose.
    // Publish only after the complete branch preflight, preserving contact
    // agreement. Exact-equal components need no mutable access at all.
    if proposed!=last { world.get_mut::<Transform>(entity).unwrap().set_if_neq(proposed); }
    for (part,(_,global)) in plant.parts.iter().zip(&plant.poses) {
        if world.get::<GlobalTransform>(part.entity)!=Some(global) {
            world.get_mut::<GlobalTransform>(part.entity).unwrap().set_if_neq(*global);
        }
    }
    true
}
fn bind(world: &World, scene: Entity, plant: Option<(bool, f64,&crate::layout::VegetationAnchor)>) -> Option<Binding> {
    let descendants = descendants(world, scene)?;
    // "Leben" belongs to the existing authored AnimationPlayer if active;
    // never run a second animation over its channels.
    if has_animation(world, &descendants) {
        return None;
    }
    let mut nodes = Vec::new();
    let mut smoke_indices = BTreeSet::new();
    for &entity in &descendants {
        let Some(name) = world.get::<Name>(entity).map(|name| name.as_str()) else { continue };
        let motion = match plant {
            Some((tree, strength,anchor)) if name == "Laub"||legacy_plant(anchor,tree).is_some_and(|p|p.node==name) =>
                Motion::Plant { tree, flexibility: strength },
            None => {
                let Some((i,_)) = cosmetics::smoke_node(world,scene,entity) else { continue; };
                if !smoke_indices.insert(i) { continue; }
                Motion::Smoke(i)
            }
            _ => continue,
        };
        let original=if let Some((tree,_,anchor))=plant{
            // Original known topology and unique leaf branch, never a
            // similarly named imported mesh or the woody Ground ancestor.
            let rig=if name=="Laub"{PlantRig::Split}else{PlantRig::Legacy(legacy_plant(anchor,tree)?)};
            if descendants.iter().filter(|&&e|named(world,e,rig.node())).count()!=1{return None;}
            Some(plant_branch(world,scene,entity,anchor,tree,rig)?)
        }else{
            if !cosmetic_only(world,entity){continue;}
            None
        };
        let Some(rest) = world.get::<Transform>(entity).copied() else { continue };
        let visibility = world.get::<Visibility>(entity).copied();
        // Native preparer must establish hidden authored smoke, not rely on
        // this nearby-only adapter to hide distant overlapping GLB puffs.
        if matches!(motion, Motion::Smoke(_))
            && (visibility != Some(Visibility::Hidden)
                || cosmetics::smoke_node(world,scene,entity).is_none_or(|(_,authored)| authored != rest)) {
            continue;
        }
        nodes.push(Node { entity, motion, rest, last: rest, rest_visibility: visibility, last_visibility: visibility,plant:original });
        if plant.is_some() && nodes.len() == 1 { break; }
        if nodes.len() == 4 { break; }
    }
    (!nodes.is_empty()).then_some(Binding { scene, nodes })
}

fn local_axes(world: &World, node: &Node, frame: LocalFrame, body: DVec3) -> Option<(Vec3, DVec3)> {
    let parent = world.get::<ChildOf>(node.entity)?.parent();
    let parent = world.get::<GlobalTransform>(parent)?;
    let (_, rotation, _) = parent.to_scale_rotation_translation();
    let local = rotation.inverse() * frame.vector_to_local(body).as_vec3();
    let anchor = frame.local_to_body(parent.transform_point(node.rest.translation).as_dvec3());
    (local.is_finite() && anchor.is_finite()).then_some((local, anchor))
}

fn apply(world: &mut World, scene:Entity, node: &mut Node, transform: Transform, visibility: Option<Visibility>) -> bool {
    if node.plant.is_some(){
        // The preflight proves this exact original cleared foliage branch.
        // Never reclassify its real SolidBlocker as an aesthetic Ignore.
        if visibility!=node.last_visibility||!publish_plant_pose(world,scene,node,transform,true){return false;}
        node.last=transform;return true;
    }
    // Restrict every mutation to the currently owned cosmetic subtree and
    // ensure a contact/animation owner did not change it since the last tick.
    if !cosmetic_only(world, node.entity)
        || world.get::<Transform>(node.entity) != Some(&node.last)
        || world.get::<Visibility>(node.entity).copied() != node.last_visibility
    {
        return false;
    }
    if transform != node.last {
        *world.get_mut::<Transform>(node.entity).unwrap() = transform;
        node.last = transform;
    }
    if visibility != node.last_visibility {
        if let (Some(next), Some(mut current)) = (visibility, world.get_mut::<Visibility>(node.entity)) {
            *current = next;
            node.last_visibility = Some(next);
        }
    }
    if matches!(node.motion,Motion::Smoke(_)){
        // Only the verified original Rauch node and single actual mesh are
        // synchronized this frame. Failure follows the same binding restore/
        // immediate hide path; never expose stale propagated smoke.
        return cosmetics::publish_smoke_pose(world,scene,node.entity);
    }
    true
}

// Retain the nearest fixed-size shortlist plus one cutoff witness, without
// allocating per resident over dense streamed patches.
fn nearest<T>(rows: &mut Vec<T>, item: T, cap: usize, key: impl Fn(&T) -> (f64, DecorId)) {
    let (distance, id) = key(&item);
    let at = rows.partition_point(|old| {
        let (d, i) = key(old);
        d.total_cmp(&distance).then(i.cmp(&id)).is_le()
    });
    if at < cap {
        if rows.len() == cap { rows.pop(); }
        rows.insert(at, item);
    }
}

impl GlobalLivingNature {
    pub fn new(seed: u64) -> Self {
        Self { seed, bindings: BTreeMap::new(), animation_scan:AnimationScan::default() }
    }

    pub fn clear(&mut self, world: &mut World) {
        world.remove_resource::<ReleasedForestRead>();
        world.remove_resource::<ReleasedCrownRead>();
        for (_, binding) in std::mem::take(&mut self.bindings) {
            restore_binding(world, binding);
        }
    }

    /// Drive after the existing decor/frost/story updates and their transform
    /// propagation. The supplied E248 view must be the current host/solo or
    /// authenticated guest read, never preview progression. The supplied
    /// decor and frost must be the same installed world: FrostSurface carries
    /// radius/raster but no world seed or authenticated identity, so only
    /// the world/session owner can establish that binding. Tree canopy and
    /// chimney witnesses come directly from the actual current paired building
    /// deformation/mark owner; absent/unconfirmed means false. No light is spawned: E248's
    /// GlobalVillagePresentation already owns warm cabin lighting.
    pub fn sync(
        &mut self, world: &mut World, decor: &GlobalDecorRuntime, frost: &FrostSurface,
        input: LivingNatureInput<'_>,
        story: impl Fn(u32) -> Option<VillagePresentation>,
        foliage_exposed: impl Fn(&World,DecorId,Entity,bool) -> bool,
        building_frost: &GlobalBuildingFrostDeform,
        marks: &dyn ConfirmedObjectFrostRead,
    ) -> Result<LivingNatureStats, &'static str> {
        if !input.valid() {
            self.clear(world);
            return Err("invalid living-nature visual frame");
        }
        let (plant_cap, building_cap, cosmetic_detail) = input.quality.budgets();
        let mut stats = LivingNatureStats::default();
        if plant_cap == 0 {
            self.clear(world);
            return Ok(stats);
        }
        // A failed/replaced/empty sync never leaves a prior release read.
        world.remove_resource::<ReleasedForestRead>();
        world.remove_resource::<ReleasedCrownRead>();
        let mut plants = Vec::with_capacity(plant_cap+1);
        let mut buildings = Vec::with_capacity(building_cap+1);
        let mut nearby_trees=0usize;
        let mut release_weight=0.0f64;
        let mut nearest_release:Option<(f64,DecorId,DVec3)>=None;
        let mut nearest_crown:Option<(f64,DecorId,Entity,DVec3)>=None;
        for resident in decor.residents() {
            let id = resident.id();
            let position = match &resident.anchor {
                DecorAnchor::Vegetation(v) => v.ground_position,
                DecorAnchor::Building(b) if b.id.seed == self.seed => b.ground_position,
                _ => continue,
            };
            let distance = position.distance(input.observer_body);
            match &resident.anchor {
                DecorAnchor::Vegetation(v) => {
                    let Some((tree, flexibility)) = flexible_kind(v) else { continue };
                    let range = if tree { 38. } else { 23. };
                    if distance >= range { continue; }
                    let Some(p) = decor.presence(id) else { continue };
                    let Some(scene) = scene_is_current(world, id, p) else { continue };
                    stats.plants_considered += 1;
                    if tree {nearby_trees+=1;}
                    if frost.frost_at(v.direction) != Some(0)
                        || !foliage_exposed(world,id,scene,tree)
                    {
                        stats.suppressed_frost += 1;
                        continue;
                    }
                    nearest(&mut plants, (distance, id, scene, v, tree, flexibility, range), plant_cap+1, |p| (p.0,p.1));
                }
                DecorAnchor::Building(b) if distance < 46. => {
                    let Some(p) = decor.presence(id) else { continue };
                    let Some(scene) = scene_is_current(world, id, p) else { continue };
                    stats.buildings_considered += 1;
                    nearest(&mut buildings, (distance, id, scene, b), building_cap+1, |b| (b.0,b.1));
                }
                _ => {}
            }
        }
        // Stable distance/ID ties regardless of residency enumeration; no
        // allocations for invisible distant scene caches.
        let plant_cut = plants.get(plant_cap).map_or(f64::INFINITY, |p| p.0);
        let smoke_cut = buildings.get(building_cap).map_or(f64::INFINITY, |p| p.0);
        plants.truncate(plant_cap);
        buildings.truncate(building_cap);
        let wanted = plants.iter().map(|p| (p.1,p.2)).chain(buildings.iter().map(|b| (b.1,b.2))).collect::<BTreeMap<_,_>>();
        let animation_scan=&mut self.animation_scan;
        let stale = self.bindings.iter().filter(|(id,b)| wanted.get(id) != Some(&b.scene)
            || animation_scan.invalid_or_animated(world,b.scene))
            .map(|(id,_)| *id).collect::<Vec<_>>();
        for id in stale {
            restore_binding(world,self.bindings.remove(&id).unwrap());
        }
        for (distance,id,scene,anchor,tree,flexibility,range) in plants {
            if !self.bindings.contains_key(&id) {
                if let Some(binding) = bind(world,scene,Some((tree,flexibility,anchor))) {
                    self.bindings.insert(id,binding);
                } else {
                    stats.skipped_noncosmetic += 1;
                    continue;
                }
            }
            let mut failed = false;
            let mut released_crown=None;
            let mut bird_branch=None;
            // The ground frost was already checked during admission and this
            // loop only consumes wind, not sample_plant's extra pigment data.
            let wind_sample = wind_at_validated(self.seed,anchor.ground_position,&input);
            // Fade before the common distance/admission cut, so changing the
            // nearby observer never removes a fully-tilted distant plant.
            let fade = smooth((range-distance)/6.).min(smooth((plant_cut-distance)/3.));
            for node in &mut self.bindings.get_mut(&id).unwrap().nodes {
                let Motion::Plant { tree, flexibility } = node.motion else { continue };
                let mut wind = wind_sample;
                if !tree {
                    for &contact in input.contacts_body {
                        let away = anchor.ground_position - contact;
                        let d = away.length();
                        let up = anchor.direction;
                        let tangent = away - up*away.dot(up);
                        if d < 1.4 {
                            wind += tangent.normalize_or_zero() * 5.0*smooth((1.4-d)/1.4);
                        }
                    }
                }
                let Some((local,leaf_anchor)) = local_axes(world,node,input.frame,wind) else { failed=true; break };
                let axis = Vec3::Y.cross(local).normalize_or_zero();
                let t = if input.reduced_motion { 0. } else { input.visual_time_s };
                let p = (t*1.25+phase(self.seed,anchor.id.0)).rem_euclid(TAU);
                let angle = if input.reduced_motion { 0. } else {
                    flexibility * CONTACT_WIND_DETAIL * fade * (wind.length()/9.).min(1.0) * (0.73+0.27*p.sin())
                };
                let mut transform=node.rest;
                if axis.length_squared()>0.0 && angle>0.0 {
                    transform.rotation=Quat::from_axis_angle(axis,angle as f32)*node.rest.rotation;
                }
                let visibility = node.rest_visibility;
                if !apply(world,scene,node,transform,visibility) { failed=true; break; }
                if angle > 0. { stats.moving_plants+=1; }
                // The bounded, already owned branch witness excludes an
                // empty/dead tree Laub, foreign mesh or hidden leaf geometry.
                // Audio itself is independent of the reduced-motion angle.
                if tree&&node.plant.as_ref().is_some_and(|p|p.parts.iter().any(|part|
                    part.mesh.is_some()&&visibly_current(world,part.entity))) {
                    released_crown=Some(leaf_anchor);
                    if node.plant.as_ref().is_some_and(|p|matches!(p.rig,PlantRig::Split)){
                        bird_branch=Some(node.entity);
                    }
                }
            }
            if failed {
                restore_binding(world,self.bindings.remove(&id).unwrap());
                stats.skipped_noncosmetic+=1;
            }else if let Some(crown)=released_crown{
                let d=crown.distance(input.observer_body);
                if d.is_finite()&&d<38. {
                    release_weight+=smooth((38.-d)/6.);
                    if nearest_release.as_ref().is_none_or(|(old,other,_)|
                        d.total_cmp(old).then(id.cmp(other)).is_lt()){
                        nearest_release=Some((d,id,crown));
                    }
                    if let Some(branch)=bird_branch.filter(|_|input.quality==LivingNatureQuality::High&&!input.reduced_motion&&d<20.){
                        if nearest_crown.as_ref().is_none_or(|(old,other,_,_)|d.total_cmp(old).then(id.cmp(other)).is_lt()){
                            nearest_crown=Some((d,id,branch,anchor.direction));
                        }
                    }
                }
            }
        }
        // One nearest currently admitted split tree, one sparse same-clock
        // visit. No second decor enumeration or geometry/vertex sweep.
        if let (Some((_,id,branch,dir)),Some(stamp),Some(sampled))=(nearest_crown,marks.presentation_stamp(),
            world.get_resource::<Time>().map(|t|t.elapsed_secs_f64())){
            if let Some((binding,node))=self.bindings.get(&id).and_then(|b|b.nodes.iter().find(|n|n.entity==branch).map(|n|(b,n))){
                if let Some(read)=crown_read(world,self.seed,binding.scene,node,dir,stamp,input,sampled){world.insert_resource(read);}
            }
        }
        // No second residency scan, no new clock, no weather/gameplay state.
        // Six nearby fully released crowns saturate density; frozen/unknown
        // trees in this actual local group conservatively reduce the share.
        if let (Some((distance_m,_,anchor)),Some(marks),Some(sampled_at_s))=(nearest_release,
            marks.presentation_stamp(),world.get_resource::<Time>().map(|t|t.elapsed_secs_f64())){
            let release=(release_weight/6.).min(1.)
                *(release_weight/nearby_trees.max(1) as f64).min(1.);
            if release.is_finite()&&release>0.&&sampled_at_s.is_finite(){
                world.insert_resource(ReleasedForestRead{
                    seed:self.seed,marks,frame:input.frame,observer:input.observer_body,anchor,
                    distance_m:distance_m as f32,release:release as f32,
                    visual_time_s:input.visual_time_s,sampled_at_s,
                });
            }
        }
        for (distance,id,scene,building) in buildings {
            if !self.bindings.contains_key(&id) {
                if let Some(binding)=bind(world,scene,None) { self.bindings.insert(id,binding); }
                else { stats.skipped_noncosmetic+=1; continue; }
            }
            let status = story(building.id.village.0)
                .filter(|s| s.progress.id == building.id.village.0);
            let fade=smooth((46.-distance)/9.).min(smooth((smoke_cut-distance)/4.));
            let chimney_clear = status.is_some_and(|s| s.habitable)
                && building_frost.chimney_clear(world,decor,marks,id);
            let mut failed=false;let mut active_nodes=0usize;
            for node in &mut self.bindings.get_mut(&id).unwrap().nodes {
                let Motion::Smoke(index)=node.motion else { continue };
                if cosmetics::smoke_node(world,scene,node.entity).is_none() {failed=true;break;}
                let Some((_,chimney))=local_axes(world,node,input.frame,DVec3::ZERO) else { failed=true;break };
                let eligible=chimney_clear && !input.reduced_motion && fade>0.;
                let mut transform=node.rest;
                let mut visibility=Some(Visibility::Hidden);
                if eligible {
                    let wind=wind_at_validated(self.seed,chimney,&input);
                    let Some((local,_))=local_axes(world,node,input.frame,wind) else { failed=true;break };
                    let offset=phase(self.seed,building.id.seed ^ (u64::from(building.id.village.0)<<8) ^ u64::from(building.id.slot))/TAU;
                    let age=(input.visual_time_s/4.0+f64::from(index)/4.0+offset).rem_euclid(1.);
                    let envelope=smooth(age/0.18)*smooth((1.-age)/0.28);
                    transform.translation+=Vec3::Y*(0.14+age as f32*1.7)
                        +local*age.powf(1.3) as f32*0.18;
                    transform.scale*= (0.12+0.78*age as f32)*(envelope*fade*cosmetic_detail) as f32;
                    visibility=Some(if envelope*fade>0.06 { Visibility::Inherited } else { Visibility::Hidden });
                }
                if !apply(world,scene,node,transform,visibility) { failed=true;break; }
                if visibility==Some(Visibility::Inherited){active_nodes+=1;}
            }
            if failed {
                restore_binding(world,self.bindings.remove(&id).unwrap());
                stats.skipped_noncosmetic+=1;
            }else{stats.active_smoke_nodes+=active_nodes;}
        }
        Ok(stats)
    }
}

#[cfg(test)]
mod performance_tests {
    use super::*;

    #[test]
    fn reusable_animation_scan_matches_complete_previous_traversal() {
        let mut world=World::new();
        let root=world.spawn_empty().id();
        let child=world.spawn(ChildOf(root)).id();
        world.spawn(ChildOf(child));
        let mut scratch=AnimationScan::default();
        let previous=|world:&World,root|descendants(world,root).is_none_or(|nodes|has_animation(world,&nodes));
        assert_eq!(scratch.invalid_or_animated(&world,root),previous(&world,root));
        assert!(!scratch.invalid_or_animated(&world,root));
        let mut player=AnimationPlayer::default();
        player.play(bevy::animation::graph::AnimationNodeIndex::new(0));
        world.entity_mut(child).insert(player);
        assert!(scratch.invalid_or_animated(&world,root));
        assert_eq!(scratch.invalid_or_animated(&world,root),previous(&world,root));
        world.entity_mut(child).remove::<AnimationPlayer>();
        assert!(!scratch.invalid_or_animated(&world,root));
        assert!(scratch.invalid_or_animated(&world,Entity::PLACEHOLDER));
        assert_eq!(scratch.invalid_or_animated(&world,root),previous(&world,root));
        for _ in 0..MAX_NODES { world.spawn(ChildOf(root)); }
        assert!(scratch.invalid_or_animated(&world,root));
        assert_eq!(scratch.invalid_or_animated(&world,root),previous(&world,root));
    }

    #[test]
    fn ordered_children_comparison_borrows_identical_live_relationships() {
        let mut world=World::new();
        let parent=world.spawn_empty().id();
        let a=world.spawn(ChildOf(parent)).id();
        let b=world.spawn(ChildOf(parent)).id();
        let actual=children(&world,parent);
        assert!(children_match(&world,parent,&actual));
        let mut swapped=actual.clone(); swapped.reverse();
        assert!(!children_match(&world,parent,&swapped));
        assert!(!children_match(&world,parent,&[a]));
        assert!(children_match(&world,b,&[]));
    }

    #[test]
    fn dense_parent_pose_pairs_are_bit_identical_for_motion_and_held_pose() {
        let root=GlobalTransform::from(Transform::from_xyz(3.,2.,-5.).with_scale(Vec3::splat(1.2)));
        let rest=Transform::from_rotation(Quat::from_rotation_y(0.31));
        let bent=Transform::from_rotation(Quat::from_rotation_x(0.02)*rest.rotation);
        let local=[rest,Transform::from_xyz(0.3,1.4,-0.5),Transform::from_xyz(-0.2,0.3,1.),Transform::from_xyz(0.1,-0.1,0.3)];
        let parent_indices=[None,Some(0usize),Some(0),Some(2)];
        for proposed in [rest,bent] {
            let mut dense=Vec::new();
            let mut old=BTreeMap::new(); let mut new=BTreeMap::new();
            for i in 0..local.len() {
                let parent=parent_indices[i].map(|p|dense[p]).unwrap_or((root,root));
                let next=if i==0{proposed}else{local[i]};
                let pair=branch_pose_pair(parent,local[i],next,proposed==rest);
                let expected_old=parent_indices[i].map(|p|old[&p]).unwrap_or(root).mul_transform(local[i]);
                let expected_new=parent_indices[i].map(|p|new[&p]).unwrap_or(root).mul_transform(next);
                assert_eq!(pair,(expected_old,expected_new));
                old.insert(i,expected_old);new.insert(i,expected_new);dense.push(pair);
            }
        }
    }
}
