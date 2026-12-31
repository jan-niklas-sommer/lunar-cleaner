//! Frost presenter for the active, paired E244 scene. Cold meshes are shared
//! by exact GLB and LOD. Only a confirmed edit gets a private, disposable skin.
//! No save state, instrument budget, currency, collider or ground writes here.
use super::{BuildingVertexWitness, CLEAR, positions, visible_node};
use crate::{
    global_decor_render::{
        DecorBodyPose,
        ice_material::{IcePalette, IceSettings},
        nature_species,
    },
    global_decor_runtime::GlobalDecorRuntime,
    global_decor_stream::{DecorAnchor, DecorId},
    global_object_frost::{
        ActiveObjectGeometry, ConfirmedObjectFrostRead, DeformedObjectMesh, DeformedObjectRestMap,
        IceFrostAttachment, ObjectMarkEntry, ObjectPresentationStamp, active_geometry,
        current_vegetation_root, frost_contact_tag,
    },
    preview_scene_contact::{SceneContactTag, TreeSurface},
    preview_snow_coverage::SnowCoverageMode,
    preview_streaming_mesh::LocalFrame,
};
use bevy::{
    camera::primitives::{Aabb, MeshAabb},
    light::NotShadowCaster,
    mesh::Indices,
    prelude::*,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
mod geometry;
use geometry::{Family, Skin};
impl super::GlobalBuildingFrostDeform {
    /// Exact detached outer transparent cabin coat surface, keyed to real
    /// original GLB geometry and the selected validated ice settings.
    /// Additional authored roof deposits/trim and overlap rules must still
    /// be proved before the complete placement is registered as Cold.
    pub fn bake_original_cabin_shell(
        source:&crate::global_object_frost::area::assets::OriginalAssetSource<'_>,
        model:&str, cfg:IceSettings,
    )->Result<crate::global_object_frost::area::CanonicalFrostSurface,crate::global_object_frost::ObjectFrostError>{
        use crate::global_object_frost::{ObjectFrostError,area::{CanonicalFrostSurface,SurfaceFamily}};
        let rows=source.cabin_rows(model)?;
        let faces=geometry::original_cabin_rest_skin(model,cfg,rows.iter()).ok_or(ObjectFrostError::MissingContactGeometry)?;
        CanonicalFrostSurface::from_validated_frost_skin(SurfaceFamily::Building,faces)
    }
}

#[cfg(test)]
mod clearance_tests;

/// These authored pieces were previously solid even after their surroundings
/// thawed. Feed them to the *existing* Y-normal presenter. Never select
/// lights, moving parts, base materials or the separately certified chimney.
pub(super) fn authored_deposit(w: &World, mesh: Entity, name: &str) -> bool {
    let Some((role, serial)) = name.rsplit_once('_') else {
        return false;
    };
    if serial.parse::<u16>().is_err() {
        return false;
    }
    let material = match role {
        "Frost_Fenstereis" | "Frost_Fluegel_Fenstereis" => "Ice",
        "Frost_Bank" | "Frost_Fluegel_Bank" | "Frost_Gelaender" | "Frost_Veranda"
        | "Frost_Stufe" | "Frost_Fass" | "Frost_Gaube" | "Frost_Holz" | "Frost_Topf"
        | "Frost_Balkon" | "Frost_Ofen" | "Frost_Ofenrohr" | "Frost_Kiste" | "Frost_Schild" => {
            "Snow"
        }
        _ => return false,
    };
    w.contains_resource::<IcePalette>()
        && w.get::<bevy::gltf::GltfMaterialName>(mesh)
            .is_some_and(|m| m.0 == material)
}

fn family(anchor: &DecorAnchor) -> Option<Family> {
    match anchor {
        DecorAnchor::Building(b) => Some(Family::House(b.model)),
        DecorAnchor::Vegetation(v) => nature_family(nature_species(v).stem),
        DecorAnchor::Road(_) => None,
    }
}

fn nature_family(stem: &str) -> Option<Family> {
    if stem.starts_with("trees/")
        || stem.starts_with("conifers/")
        || stem.starts_with("shrub-flower/bush")
        || stem.ends_with("/berry_bush")
        || stem.ends_with("/fallen_log")
        || stem.ends_with("/root_stump")
    {
        Some(Family::Wood)
    } else if stem.starts_with("rocks-deadwood/") {
        Some(Family::Rock)
    } else {
        None // no inflated alpha cards, blades of grass or tiny flowers
    }
}

struct Template {
    skin: Skin,
    mesh: Handle<Mesh>,
    bounds: Aabb,
}
struct Draw {
    near: Entity,
    far: Entity,
    level: usize,
    geometry: ActiveObjectGeometry,
    // Record the exact bounds already calculated by the production mesh owner.
    bounds: Aabb,
}
struct Coat {
    root: Entity,
    base: Entity,
    paired: Option<Entity>,
    pose: DecorBodyPose,
    frame: LocalFrame,
    template: Arc<Template>,
    draw: Option<Draw>,
    local: Option<Skin>,
    owned: Option<Handle<Mesh>>,
    applied: Vec<ObjectMarkEntry>,
    moving: bool,
}

impl Coat {
    fn spawn(&mut self, w: &mut World, id: DecorId, palette: &IcePalette) -> Option<()> {
        let tr = self.pose.transform(self.frame);
        let mut spawn = |far| {
            let e = w
                .spawn((
                    Mesh3d(self.template.mesh.clone()),
                    tr,
                    GlobalTransform::from(tr),
                    self.template.bounds,
                    Visibility::Inherited,
                    InheritedVisibility::VISIBLE,
                    NotShadowCaster,
                ))
                .id();
            palette.bind_pass(w, e, far);
            e
        };
        let near = spawn(false);
        let far = spawn(true);
        // Both views use the exact same mesh and transform. One token, even
        // inside the dither transition. A cleared triangle belongs to neither.
        w.entity_mut(near).insert(IceFrostAttachment {
            id,
            base: self.base,
            paired_frost: self.paired,
            produced_frame: self.frame,
        });
        let Some((geometry, tag)) = active_geometry(w, near).ok().zip(
            frost_contact_tag(w, near, SnowCoverageMode::ShaderVertexAlpha)
                .ok()
                .flatten(),
        ) else {
            w.despawn(near);
            w.despawn(far);
            return None;
        };
        w.entity_mut(near).insert((
            tag,
            TreeSurface::Caps(vec![(self.template.skin.tris.len(), None)]),
        ));
        self.draw = Some(Draw {
            near,
            far,
            level: palette.level,
            geometry,
            bounds: self.template.bounds,
        });
        Some(())
    }

    fn remove_render(&mut self, w: &mut World) {
        if let Some(draw) = self.draw.take() {
            for e in [draw.near, draw.far] {
                if w.get_entity(e).is_ok() {
                    w.despawn(e);
                }
            }
        }
        if let Some(h) = self.owned.take() {
            w.resource_mut::<Assets<Mesh>>().remove(h.id());
        }
        self.local = None;
        self.moving = false;
    }

    fn publish(&mut self, w: &mut World) -> Option<()> {
        let skin = self.local.as_ref()?;
        let Some(mesh) = skin.mesh() else {
            self.remove_render(w);
            return Some(());
        };
        let draw = self.draw.as_mut()?;
        let live = positions(&mesh)?.to_vec();
        let Some(Indices::U32(idx)) = mesh.indices() else {
            return None;
        };
        let indices = idx.clone();
        let count = indices.len() / 3;
        let bounds = mesh.get_aabb()?;
        let mut assets = w.resource_mut::<Assets<Mesh>>();
        let handle = if let Some(h) = &self.owned {
            *assets.get_mut(h)? = mesh;
            h.clone()
        } else {
            let h = assets.add(mesh);
            self.owned = Some(h.clone());
            h
        };
        let map = DeformedObjectRestMap::new(
            draw.geometry,
            self.template.mesh.id(),
            handle.id(),
            skin.vertices.iter().map(|v| v.rest().as_dvec3()).collect(),
            live,
            indices,
        )?;
        w.entity_mut(draw.near).insert((
            DeformedObjectMesh,
            map,
            TreeSurface::Caps(vec![(count, None)]),
        ));
        for e in [draw.near, draw.far] {
            w.entity_mut(e).insert((Mesh3d(handle.clone()), bounds));
        }
        draw.bounds = bounds;
        Some(())
    }

    #[cfg(test)]
    fn update(
        &mut self,
        w: &mut World,
        palette: &IcePalette,
        frame: LocalFrame,
        marks: &dyn ConfirmedObjectFrostRead,
        entries: &[ObjectMarkEntry],
        step: f32,
        fresh: bool,
    ) -> Option<()> {
        let dirty=self.applied!=entries;
        self.update_indexed(w,palette,frame,marks,entries,step,fresh,dirty,None)
    }

    fn update_indexed(
        &mut self,
        w: &mut World,
        palette: &IcePalette,
        frame: LocalFrame,
        marks: &dyn ConfirmedObjectFrostRead,
        entries: &[ObjectMarkEntry],
        step: f32,
        fresh: bool,
        dirty:bool,
        indices:Option<&[usize]>,
    ) -> Option<()> {
        if self.draw.is_none() {
            // A completely retracted skin has no draw transforms or picker
            // tokens. Retain its proof only for this exact confirmed source.
            self.frame = frame;
            return Some(());
        }
        let draw = self.draw.as_mut()?;
        if self.frame != frame {
            let tr = self.pose.transform(frame);
            for e in [draw.near, draw.far] {
                w.entity_mut(e).insert((tr, GlobalTransform::from(tr)));
            }
            w.get_mut::<IceFrostAttachment>(draw.near)?.produced_frame = frame;
            self.frame = frame;
        }
        if draw.level != palette.level {
            w.entity_mut(draw.near).insert(palette.range(false));
            w.entity_mut(draw.far).insert(palette.range(true));
            draw.level = palette.level;
        }
        if dirty {
            use crate::global_object_frost::presentation_cache::exact_group_indices;
            // Last successful coat version always precedes the shared frame
            // suffix. On replacement/missing history, diff actual rows.
            let indexed=indices.filter(|i|!fresh&&exact_group_indices(&self.applied,entries,i));
            let changed:Vec<_>=if let Some(indices)=indexed{
                indices.iter().filter_map(|&i|{
                    let m=&entries[i];
                    (self.applied.get(i)!=Some(m)).then_some(m)
                }).collect()
            }else{
                entries.iter().enumerate()
                    .filter_map(|(i,m)|(self.applied.get(i)!=Some(m)).then_some(m)).collect()
            };
            let skin = self.local.get_or_insert_with(|| self.template.skin.clone());
            skin.confirm(draw.geometry, self.pose, marks, &changed, fresh)?;
            if let Some(indices)=indexed{
                for &i in indices{
                    if let Some(old)=self.applied.get_mut(i){*old=entries[i].clone();}
                    else {self.applied.push(entries[i].clone());}
                }
            }else{
                self.applied.clear();
                self.applied.extend_from_slice(entries);
            }
        }
        if dirty || self.moving {
            self.moving = self.local.as_mut()?.advance(step);
            self.publish(w)?;
        }
        Some(())
    }
}

#[derive(Default)]
pub(super) struct Coatings {
    templates: BTreeMap<String, Arc<Template>>,
    rejected: BTreeSet<String>,
    active: BTreeMap<DecorId, Coat>,
    applied_versions: crate::global_object_frost::presentation_cache::Versions,
    last_stamp:Option<ObjectPresentationStamp>,
    owners: BTreeMap<Entity, DecorId>,
    presented: Option<LocalFrame>,
    exempt: Vec<(DecorId, Entity)>,
}

impl super::GlobalBuildingFrostDeform {
    /// Real currently rendered coating ownership for the conservative peer
    /// optical SOURCE audit. This is not a ray hit or a clearance claim.
    /// The near pass alone carries the actual contact; the paired far pass
    /// has the same issued mesh, current pose and private range/material.
    /// Do not infer this witness merely from an IceFrostAttachment token.
    pub(crate) fn optical_ice_read(
        &self, world: &World, mesh: Entity, frame: LocalFrame, stamp: ObjectPresentationStamp,
    ) -> Option<(ActiveObjectGeometry, Entity, Option<Entity>, Entity)> {
        use crate::global_decor_render::ice_material::{IceMaterial, owns_ice_range};
        use bevy::camera::visibility::VisibilityRange;
        let coatings = &self.coatings;
        if self.mark_revision != Some(stamp) || coatings.presented != Some(frame) { return None; }
        let id = *coatings.owners.get(&mesh)?;
        let coat = coatings.active.get(&id)?;
        let draw = coat.draw.as_ref()?;
        let palette = world.get_resource::<IcePalette>()?;
        if palette.settings.validate().is_err() || palette.level >= 3 || draw.level != palette.level
            || !world.get_resource::<Assets<Shader>>()?.contains(&palette.shader)
            || draw.near != mesh || draw.near == draw.far || coat.frame != frame
            || !coat_rows_match(&self.coatings.applied_versions,&self.versions,&self.mark_cache,id,coat)
            || world.get::<IceFrostAttachment>(mesh) != Some(&IceFrostAttachment {
                id, base: coat.base, paired_frost: coat.paired, produced_frame: frame,
            })
            || world.get::<SceneContactTag>(mesh) != Some(&SceneContactTag::ShaderVertexAlpha(mesh.to_bits()))
            || world.get::<SceneContactTag>(draw.far).is_some()
            || world.get::<IceFrostAttachment>(draw.far).is_some()
        { return None; }
        let geometry = active_geometry(world, mesh).ok()?;
        if geometry != draw.geometry || geometry.root != coat.root || geometry.id != id
            || geometry.scene != coat.paired.unwrap_or(coat.base) { return None; }
        let actual_pose = world.get::<DecorBodyPose>(coat.root)?;
        if actual_pose.origin != coat.pose.origin || actual_pose.x != coat.pose.x
            || actual_pose.y != coat.pose.y || actual_pose.z != coat.pose.z || actual_pose.scale != coat.pose.scale
        { return None; }
        let expected = coat.pose.transform(frame).compute_affine();
        let matches_pose = |actual: bevy::math::Affine3A| actual.is_finite()
            && actual.translation.distance(expected.translation) <= 0.001
            && actual.matrix3.x_axis.distance(expected.matrix3.x_axis) <= 0.0001
            && actual.matrix3.y_axis.distance(expected.matrix3.y_axis) <= 0.0001
            && actual.matrix3.z_axis.distance(expected.matrix3.z_axis) <= 0.0001;
        let handle = coat.owned.as_ref().unwrap_or(&coat.template.mesh);
        if world.get_resource::<Assets<Mesh>>()?.get(handle).is_none()
            || !draw.bounds.center.is_finite() || !draw.bounds.half_extents.is_finite()
            || draw.bounds.half_extents.cmplt(bevy::math::Vec3A::ZERO).any()
            || coat.owned.is_some() != world.get::<DeformedObjectMesh>(mesh).is_some()
            || coat.owned.is_some() != world.get::<DeformedObjectRestMap>(mesh).is_some()
        { return None; }
        let materials = world.get_resource::<Assets<IceMaterial>>()?;
        for (entity, material, distant) in [(draw.near, &palette.near, false), (draw.far, &palette.distant, true)] {
            if !visible_node(world, entity) || !world.get::<InheritedVisibility>(entity)?.get()
                || world.get::<ChildOf>(entity).is_some()
                || world.get::<Mesh3d>(entity).map(|h| &h.0) != Some(handle)
                || world.get::<Aabb>(entity) != Some(&draw.bounds)
                || world.get::<MeshMaterial3d<IceMaterial>>(entity).map(|m| &m.0) != Some(material)
                || !materials.contains(material.id())
                || world.get::<VisibilityRange>(entity) != Some(&palette.range(distant))
                || !owns_ice_range(world, entity, world.get::<VisibilityRange>(entity)?)
                || !matches_pose(world.get::<Transform>(entity)?.compute_affine())
                || !matches_pose(world.get::<GlobalTransform>(entity)?.affine())
            { return None; }
        }
        Some((geometry, coat.base, coat.paired, draw.far))
    }
    /// Conjunct for wind, pollen and outgoing visual-only LOD admission.
    /// A vanished snow cap says nothing about ice on the original foliage.
    /// Missing, stale, unsupported or still retreating skins never certify it.
    pub(crate) fn original_ice_clear(
        &self,
        world: &World,
        id: DecorId,
        scene: Entity,
        frame: LocalFrame,
        stamp: ObjectPresentationStamp,
    ) -> bool {
        let c = &self.coatings;
        if self.mark_revision != Some(stamp) || c.presented != Some(frame) {
            return false;
        }
        let Some(root) = current_vegetation_root(world, id, scene) else {
            return false;
        };
        let Some(coat) = c.active.get(&id) else {
            // Only a known, explicitly excluded species such as grass.
            // A failed GLB, missing scene or unloaded shader is not an exemption.
            return c.exempt.contains(&(id, scene));
        };
        coat.root == root
            && coat.base == scene
            && coat.frame == frame
            && coat.draw.is_none()
            && coat.owned.is_none()
            && !coat.moving
            && !coat.applied.is_empty()
            && coat_rows_match(&c.applied_versions,&self.versions,&self.mark_cache,id,coat)
    }
}
/// Version-backed proof in production. No-version callers retain the strict
/// original row equality (including the existing isolated CPU fixtures);
/// a missing canonical group is not an implicit cleared nonempty group.
fn coat_rows_match(applied:&crate::global_object_frost::presentation_cache::Versions,
    versions:&crate::global_object_frost::presentation_cache::Versions,
    cache:&BTreeMap<DecorId,Vec<ObjectMarkEntry>>,id:DecorId,coat:&Coat)->bool{
    if let Some(version)=versions.get(&id){
        applied.get(&id)==Some(version)&&cache.contains_key(&id)
    }else{
        coat.applied.as_slice()==cache.get(&id).map_or(&[][..],Vec::as_slice)
    }
}
impl Coatings {
    pub(super) fn clear(&mut self, w: &mut World) {
        for (_, mut c) in std::mem::take(&mut self.active) {
            c.remove_render(w);
        }
        self.owners.clear();
        self.applied_versions.clear();
        self.last_stamp=None;
        self.presented = None;
        self.exempt.clear();
        // Last strong handle releases every shared Bevy asset on session reset.
        self.templates.clear();
        self.rejected.clear();
    }
    pub(super) fn witness(&self, e: Entity, i: usize) -> Option<BuildingVertexWitness> {
        let c = self.active.get(self.owners.get(&e)?)?;
        if c.draw.as_ref()?.near != e {
            return None;
        }
        let v = c
            .local
            .as_ref()
            .unwrap_or(&c.template.skin)
            .vertices
            .get(i)?;
        Some(BuildingVertexWitness {
            rest_mesh: v.rest(),
            current_mesh: v.live(),
            rest_plane: v.rest(),
            current_plane: v.live(),
            support_y: v.base.y,
            shown: v.shown,
        })
    }

    pub(super) fn sync(
        &mut self,
        w: &mut World,
        d: &GlobalDecorRuntime,
        marks: &dyn ConfirmedObjectFrostRead,
        frame: LocalFrame,
        cache: &BTreeMap<DecorId, Vec<ObjectMarkEntry>>,
        versions:&crate::global_object_frost::presentation_cache::Versions,
        dt: f32,
    ) {
        self.presented = None;
        self.exempt.clear();
        let Some(palette) = w.get_resource::<IcePalette>().cloned() else {
            if !self.active.is_empty() {
                self.clear(w);
            }
            return;
        };
        if !w.resource::<Assets<Shader>>().contains(&palette.shader) {
            if !self.active.is_empty() {
                self.clear(w);
            }
            return;
        }
        let Some(stamp)=marks.presentation_stamp() else{self.clear(w);return;};
        let changes=crate::global_object_frost::presentation_cache::changed_rows(marks,self.last_stamp,stamp);
        let step = dt.min(0.1) / palette.settings.schmelze_s;
        let applied=&self.applied_versions;
        self.active.retain(|&id, c| {
            let valid = d.presence(id).is_some_and(|p| {
                p.visible.is_some()
                    && p.root == c.root
                    && p.active_main == Some(c.base)
                    && p.active_frost == c.paired
            }) && visible_node(w, c.root)
                && visible_node(w, c.base)
                && c.paired.is_none_or(|e| visible_node(w, e))
                && match c.draw.as_ref() {
                    Some(dr) => w.get_entity(dr.near).is_ok() && w.get_entity(dr.far).is_ok(),
                    // Re-sample a completed object if its own confirmed marks
                    // change, even if a different frost attachment took the hit.
                    None => !c.applied.is_empty()&&(
                        coat_rows_match(applied,versions,cache,id,c)
                        || changes.as_ref().is_none_or(|rows|!rows.contains_key(&id))
                            &&cache.get(&id)==Some(&c.applied)
                    ),
                };
            if !valid {
                if let Some(draw) = &c.draw {
                    self.owners.remove(&draw.near);
                }
                c.remove_render(w);
            }
            valid
        });
        self.applied_versions.retain(|id,_|self.active.contains_key(id));
        for r in d.residents() {
            let id = r.id();
            let entries = cache.get(&id).map_or(&[][..], Vec::as_slice);
            let fresh = !self.active.contains_key(&id);
            if fresh {
                let Some(family) = family(&r.anchor) else {
                    if matches!(r.anchor, DecorAnchor::Vegetation(_))
                        && let Some(p) = d.presence(id)
                        && p.visible.is_some()
                        && let Some(scene) = p.active_main
                    {
                        self.exempt.push((id, scene));
                    }
                    continue;
                };
                let Some(p) = d.presence(id) else {
                    continue;
                };
                let (Some(base), Some(_)) = (p.active_main, p.visible) else {
                    continue;
                };
                if !visible_node(w, p.root)
                    || !visible_node(w, base)
                    || matches!(family, Family::House(_))
                        && p.active_frost.is_none_or(|e| !visible_node(w, e))
                {
                    continue;
                }
                let Some(&pose) = w.get::<DecorBodyPose>(p.root) else {
                    continue;
                };
                let Some(path) = w.get::<Name>(base).map(Name::as_str) else {
                    continue;
                };
                if self.rejected.contains(path) {
                    continue;
                }
                let template = if let Some(t) = self.templates.get(path) {
                    t.clone()
                } else {
                    let Some(skin) = Skin::from_scene(w, p.root, base, family, palette.settings)
                    else {
                        warn!("ICE_SHELL: no supported exposed triangles in {path}");
                        self.rejected.insert(path.to_owned());
                        continue;
                    };
                    let path = path.to_owned();
                    let mesh = skin.mesh().expect("nonempty frozen surface");
                    let bounds = mesh.get_aabb().expect("frozen surface has vertices");
                    let mesh = w.resource_mut::<Assets<Mesh>>().add(mesh);
                    let t = Arc::new(Template { skin, mesh, bounds });
                    self.templates.insert(path, t.clone());
                    t
                };
                let mut coat = Coat {
                    root: p.root,
                    base,
                    paired: p.active_frost,
                    pose,
                    frame,
                    template,
                    draw: None,
                    local: None,
                    owned: None,
                    applied: Vec::new(),
                    moving: false,
                };
                if coat.spawn(w, id, &palette).is_none() {
                    continue;
                }
                self.owners.insert(coat.draw.as_ref().unwrap().near, id);
                self.active.insert(id, coat);
            }
            let c = self.active.get_mut(&id).unwrap();
            let token = c.draw.as_ref().map(|dr| dr.near);
            let indices=changes.as_ref().and_then(|m|m.get(&id)).map(Vec::as_slice);
            // A complete fallback can stamp many equal groups. Only then
            // compare the actual full rows so that a rebaseline alone does
            // not re-evaluate or respawn a settled unchanged coat.
            let dirty=!coat_rows_match(&self.applied_versions,versions,cache,id,c)
                &&(indices.is_some()||c.applied!=entries);
            let valid = c
                .update_indexed(w, &palette, frame, marks, entries, step, fresh,dirty,indices)
                .is_some();
            if valid {
                if let Some(&v)=versions.get(&id){self.applied_versions.insert(id,v);}
                else{self.applied_versions.remove(&id);}
            }else{self.applied_versions.remove(&id);}
            if !valid || c.draw.is_none() {
                if let Some(e) = token {
                    self.owners.remove(&e);
                }
                if !valid {
                    warn!("ICE_SHELL: rejected unconfirmed or invalid geometry on {id:?}");
                    c.remove_render(w);
                    self.active.remove(&id);
                }
            }
        }
        self.templates.retain(|_, t| Arc::strong_count(t) > 1);
        self.last_stamp=Some(stamp);
        self.presented = Some(frame);
    }
}
