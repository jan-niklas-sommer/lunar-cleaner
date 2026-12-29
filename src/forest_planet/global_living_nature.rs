//! E255: bounded, read-only living-world presentation over E244 residency.
//! No second clock/weather, layout, frost/track mask, progress or economy.
//! Only explicitly cosmetic authored nodes may move. Original GLBs and
//! gameplay/contact transforms are not rewritten.
use crate::{
    global_building_frost_deform::GlobalBuildingFrostDeform,
    global_frost_scene::cosmetics,
    global_object_frost::ConfirmedObjectFrostRead,
    global_decor_render::{DecorBaseSlot, DecorCurrentLod, DecorIdentity, DecorPresence, DecorScene, nature_species},
    global_decor_runtime::GlobalDecorRuntime,
    global_decor_stream::{DecorAnchor, DecorId},
    layout::{VegetationId, VegetationKind},
    preview_scene_contact::SceneContactTag,
    preview_story::VillagePresentation,
    preview_streaming_mesh::LocalFrame,
    thaw::FrostSurface,
};
use bevy::{animation::AnimationPlayer, math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};

const MAX_PLANTS: usize = 96;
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
            Self::Low => (32, 3, 0.72),
            Self::Balanced => (64, 5, 0.90),
            Self::High => (MAX_PLANTS, MAX_BUILDINGS, 1.),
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
    let Some(up) = body.try_normalize() else { return DVec3::ZERO };
    if !input.valid() {
        return DVec3::ZERO;
    }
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
struct Node {
    entity: Entity,
    motion: Motion,
    rest: Transform,
    last: Transform,
    rest_visibility: Option<Visibility>,
    last_visibility: Option<Visibility>,
}
struct Binding {
    scene: Entity,
    nodes: Vec<Node>,
}
#[derive(Resource)]
pub struct GlobalLivingNature {
    seed: u64,
    bindings: BTreeMap<DecorId, Binding>,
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

fn restore(world: &mut World, scene: Entity, node: &Node) {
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
    for node in binding.nodes {
        restore(world, binding.scene, &node);
    }
}

fn flexible_kind(anchor: &crate::layout::VegetationAnchor) -> Option<(bool, f64)> {
    let stem = nature_species(anchor).stem;
    match anchor.kind {
        VegetationKind::Conifer | VegetationKind::Broadleaf | VegetationKind::Birch => Some((true, 0.012)),
        VegetationKind::Meadow if stem.ends_with("/grass_a") || stem.ends_with("/grass_sparse") || stem.ends_with("/dry_tuft") => Some((false, 0.12)),
        VegetationKind::ShorePlant => Some((false, 0.086)),
        VegetationKind::Understory if stem.ends_with("/fern") || stem.ends_with("/plant_flowering") => Some((false, 0.065)),
        _ => None,
    }
}

fn has_animation(world: &World, nodes: &[Entity]) -> bool {
    nodes.iter().any(|e| world.get::<AnimationPlayer>(*e)
        .is_some_and(|p| p.playing_animations().next().is_some()))
}
fn bind(world: &World, scene: Entity, plant: Option<(bool, f64)>) -> Option<Binding> {
    let descendants = descendants(world, scene)?;
    // "Leben" belongs to the existing authored AnimationPlayer if active;
    // never run a second animation over its channels.
    if has_animation(world, &descendants) {
        return None;
    }
    let mut nodes = Vec::new();
    let mut smoke_indices = BTreeSet::new();
    for entity in descendants {
        let Some(name) = world.get::<Name>(entity).map(|name| name.as_str()) else { continue };
        let motion = match plant {
            Some((tree, strength)) if name == (if tree { "Laub" } else { "Ground" }) =>
                Motion::Plant { tree, flexibility: strength },
            None => {
                let Some((i,_)) = cosmetics::smoke_node(world,scene,entity) else { continue; };
                if !smoke_indices.insert(i) { continue; }
                Motion::Smoke(i)
            }
            _ => continue,
        };
        if !cosmetic_only(world, entity) { continue; }
        let Some(rest) = world.get::<Transform>(entity).copied() else { continue };
        let visibility = world.get::<Visibility>(entity).copied();
        // Native preparer must establish hidden authored smoke, not rely on
        // this nearby-only adapter to hide distant overlapping GLB puffs.
        if matches!(motion, Motion::Smoke(_))
            && (visibility != Some(Visibility::Hidden)
                || cosmetics::smoke_node(world,scene,entity).is_none_or(|(_,authored)| authored != rest)) {
            continue;
        }
        nodes.push(Node { entity, motion, rest, last: rest, rest_visibility: visibility, last_visibility: visibility });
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
        Self { seed, bindings: BTreeMap::new() }
    }

    pub fn clear(&mut self, world: &mut World) {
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
        canopy_exposed: impl Fn(VegetationId) -> bool,
        building_frost: &GlobalBuildingFrostDeform,
        marks: &dyn ConfirmedObjectFrostRead,
    ) -> Result<LivingNatureStats, &'static str> {
        if !input.valid() {
            self.clear(world);
            return Err("invalid living-nature visual frame");
        }
        let (plant_cap, building_cap, detail) = input.quality.budgets();
        let mut stats = LivingNatureStats::default();
        if plant_cap == 0 {
            self.clear(world);
            return Ok(stats);
        }
        let mut plants = Vec::with_capacity(plant_cap+1);
        let mut buildings = Vec::with_capacity(building_cap+1);
        for resident in decor.residents() {
            let id = resident.id();
            let position = match &resident.anchor {
                DecorAnchor::Vegetation(v) => v.ground_position,
                DecorAnchor::Building(b) if b.id.seed == self.seed => b.ground_position,
                _ => continue,
            };
            let distance = position.distance(input.observer_body);
            let Some(p) = decor.presence(id) else { continue };
            let Some(scene) = scene_is_current(world, id, p) else { continue };
            match &resident.anchor {
                DecorAnchor::Vegetation(v) => {
                    let Some((tree, flexibility)) = flexible_kind(v) else { continue };
                    let range = if tree { 38. } else { 23. };
                    if distance >= range { continue; }
                    stats.plants_considered += 1;
                    if frost.frost_at(v.direction) != Some(0)
                        || (tree && !canopy_exposed(v.id))
                    {
                        stats.suppressed_frost += 1;
                        continue;
                    }
                    nearest(&mut plants, (distance, id, scene, v, tree, flexibility, range), plant_cap+1, |p| (p.0,p.1));
                }
                DecorAnchor::Building(b) if distance < 46. => {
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
        let stale = self.bindings.iter().filter(|(id,b)| wanted.get(id) != Some(&b.scene)
            || descendants(world,b.scene).is_none_or(|nodes| has_animation(world,&nodes)))
            .map(|(id,_)| *id).collect::<Vec<_>>();
        for id in stale {
            restore_binding(world,self.bindings.remove(&id).unwrap());
        }
        for (distance,id,scene,anchor,tree,flexibility,range) in plants {
            if !self.bindings.contains_key(&id) {
                if let Some(binding) = bind(world,scene,Some((tree,flexibility))) {
                    self.bindings.insert(id,binding);
                } else {
                    stats.skipped_noncosmetic += 1;
                    continue;
                }
            }
            let mut failed = false;
            let sample = sample_plant(self.seed,anchor.id,anchor.ground_position,anchor.direction,frost,&input);
            // Fade before the distance or density cut, so changing a nearby
            // budget never removes a fully-tilted distant plant.
            let fade = smooth((range-distance)/6.).min(smooth((plant_cut-distance)/3.));
            for node in &mut self.bindings.get_mut(&id).unwrap().nodes {
                let Motion::Plant { tree, flexibility } = node.motion else { continue };
                let mut wind = sample.wind_body_mps;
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
                let Some((local,_)) = local_axes(world,node,input.frame,wind) else { failed=true; break };
                let axis = Vec3::Y.cross(local).normalize_or_zero();
                let t = if input.reduced_motion { 0. } else { input.visual_time_s };
                let p = (t*1.25+phase(self.seed,anchor.id.0)).rem_euclid(TAU);
                let angle = if input.reduced_motion { 0. } else {
                    flexibility * detail * fade * (wind.length()/9.).min(1.0) * (0.73+0.27*p.sin())
                };
                let mut transform=node.rest;
                if axis.length_squared()>0.0 && angle>0.0 {
                    transform.rotation=Quat::from_axis_angle(axis,angle as f32)*node.rest.rotation;
                }
                let visibility = node.rest_visibility;
                if !apply(world,scene,node,transform,visibility) { failed=true; break; }
                if angle > 0. { stats.moving_plants+=1; }
            }
            if failed {
                restore_binding(world,self.bindings.remove(&id).unwrap());
                stats.skipped_noncosmetic+=1;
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
                    let wind=wind_at(self.seed,chimney,&input);
                    let Some((local,_))=local_axes(world,node,input.frame,wind) else { failed=true;break };
                    let offset=phase(self.seed,building.id.seed ^ (u64::from(building.id.village.0)<<8) ^ u64::from(building.id.slot))/TAU;
                    let age=(input.visual_time_s/4.0+f64::from(index)/4.0+offset).rem_euclid(1.);
                    let envelope=smooth(age/0.18)*smooth((1.-age)/0.28);
                    transform.translation+=Vec3::Y*(0.14+age as f32*1.7)
                        +local*age.powf(1.3) as f32*0.18;
                    transform.scale*= (0.12+0.78*age as f32)*(envelope*fade*detail) as f32;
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
