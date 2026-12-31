//! E248 read-only visual projection of confirmed story milestones onto E244
//! resident stable building roots. No heat/door/frost/material/wallet authority.
use crate::{
    global_decor_render::{
        DecorBaseSlot, DecorCurrentLod, DecorIdentity, DecorPresence, DecorScene,
    },
    global_decor_runtime::GlobalDecorRuntime,
    global_decor_stream::{DecorAnchor, DecorId},
    global_story_adapter::{GlobalStoryAdapter, GlobalStoryView},
    layout::ForestLayout,
    preview_story::{StorySettings, VillagePresentation},
    preview_world_placements::{PlacementId, WorldBuilding},
    progression::ProgressWorldId,
    receipt_regions::RegionPartition,
    thaw::FrostSurface,
};
use bevy::prelude::*;
use std::collections::BTreeMap;
#[path = "preview_building_data.rs"]
mod building_data;
// V2-only plan adapter. Never called by this historical presentation sync.
#[path = "world_design/village_decor.rs"]
pub(crate) mod village_decor;

/// Attached only to a currently visible, verified E244 stable building root.
/// UI may display this same canonical status; it cannot grant rewards.
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub struct VillageRestoreStatus {
    pub building: PlacementId,
    pub presentation: VillagePresentation,
}
/// A single low range, non-shadowing warm interior light per active cabin.
/// Frost shell and local window materials remain under their existing owners.
#[derive(Component, Clone, Copy, Debug, Eq, PartialEq)]
pub struct VillageWarmLight(pub PlacementId);
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VillagePresentationTick {
    pub active_buildings: usize,
    pub warm_cabins: usize,
    pub changed_roots: usize,
}
#[derive(Clone, Copy)]
struct Applied {
    root: Entity,
    light: Option<Entity>,
    // One bounded check per actual active base LOD. A future authored light
    // must not receive our additional generated interior lamp.
    checked_base:Option<(Entity,bool)>,
}
/// Transient render-only ownership/lifecycle index, never serialized. Construct
/// once from the same frozen profile as the canonical story partition.
#[derive(Resource)]
pub struct GlobalVillagePresentation {
    world: ProgressWorldId,
    applied: BTreeMap<PlacementId, Applied>,
}
impl GlobalVillagePresentation {
    pub fn new(
        layout: &ForestLayout,
        surface: &FrostSurface,
        settings: &StorySettings,
    ) -> Result<Self, String> {
        let partition =
            RegionPartition::from_layout(layout, surface, settings.village_region_extra_m)
                .map_err(|e| format!("{e:?}"))?;
        Ok(Self {
            world: partition.world(),
            applied: BTreeMap::new(),
        })
    }
    /// Native session startup already owns the exact validated story
    /// partition. Reuse its identity instead of reloading a profile or
    /// constructing a second RegionPartition for presentation.
    pub(crate) fn from_confirmed_host(story:&GlobalStoryAdapter)->Self {
        Self{world:story.world(),applied:BTreeMap::new()}
    }
    /// Guest starts from the actual independently validated read-only view,
    /// never a placeholder accumulator or second region partition.
    pub(crate) fn from_confirmed_guest(story:&GlobalStoryView)->Self {
        Self{world:story.world(),applied:BTreeMap::new()}
    }
    /// Call once after decor tick/activation and confirmed story callbacks.
    /// Rebase and LOD swaps preserve the stable root and its one light.
    pub fn sync_host(
        &mut self,
        world: &mut World,
        decor: &GlobalDecorRuntime,
        story: &GlobalStoryAdapter,
    ) -> Result<VillagePresentationTick, String> {
        self.sync(world, decor, story.world(), |id| story.village(id))
    }
    /// Guest receives only the validated restored read-only story snapshot.
    pub fn sync_guest(
        &mut self,
        world: &mut World,
        decor: &GlobalDecorRuntime,
        story: &GlobalStoryView,
    ) -> Result<VillagePresentationTick, String> {
        self.sync(world, decor, story.world(), |id| story.village(id))
    }
    fn sync(
        &mut self,
        world: &mut World,
        decor: &GlobalDecorRuntime,
        profile: ProgressWorldId,
        story: impl Fn(u32) -> Option<VillagePresentation>,
    ) -> Result<VillagePresentationTick, String> {
        self.sync_buildings(
            world,
            profile,
            decor.residents().filter_map(|r| match &r.anchor {
                DecorAnchor::Building(b) => decor.presence(r.id()).map(|p| (b, p)),
                _ => None,
            }),
            story,
        )
    }
    fn clear_one(world: &mut World, id: PlacementId, applied: Applied) {
        if let Some(light) = applied.light
            && world
                .get::<VillageWarmLight>(light)
                .is_some_and(|l| l.0 == id)
        {
            let _ = world.despawn(light);
        }
        if world
            .get::<VillageRestoreStatus>(applied.root)
            .is_some_and(|s| s.building == id)
        {
            world
                .entity_mut(applied.root)
                .remove::<VillageRestoreStatus>();
        }
    }
    pub fn clear(&mut self, world: &mut World) {
        for (id, p) in std::mem::take(&mut self.applied) {
            Self::clear_one(world, id, p);
        }
    }
    fn sync_buildings<'a>(
        &mut self,
        world: &mut World,
        profile: ProgressWorldId,
        buildings: impl IntoIterator<Item = (&'a WorldBuilding, DecorPresence)>,
        story: impl Fn(u32) -> Option<VillagePresentation>,
    ) -> Result<VillagePresentationTick, String> {
        if profile != self.world {
            self.clear(world);
            return Err("foreign confirmed story world".into());
        }
        let mut desired = BTreeMap::new();
        for (building, p) in buildings {
            if building.id.seed != profile.seed || !active(world, building.id, p) {
                continue;
            }
            let Some(status) = story(building.id.village.0) else {
                continue;
            };
            if status.progress.id != building.id.village.0 {
                continue;
            }
            let Some(scene)=p.active_main else{continue;};
            if desired
                .insert(building.id, (building, p.root, scene, status))
                .is_some()
            {
                self.clear(world);
                return Err("duplicate active village placement".into());
            }
        }
        let mut stats = VillagePresentationTick::default();
        let stale: Vec<_> = self
            .applied
            .iter()
            .filter(|(id, p)| desired.get(id).is_none_or(|(_, root, _, _)| *root != p.root))
            .map(|(id, p)| (*id, *p))
            .collect();
        for (id, p) in stale {
            Self::clear_one(world, id, p);
            self.applied.remove(&id);
        }
        for (id, (building, root, scene, status)) in desired {
            stats.active_buildings += 1;
            let marker = VillageRestoreStatus {
                building: id,
                presentation: status,
            };
            if world.get::<VillageRestoreStatus>(root) != Some(&marker) {
                world.entity_mut(root).insert(marker);
                stats.changed_roots += 1;
            }
            let entry = self
                .applied
                .entry(id)
                .or_insert(Applied { root, light: None,checked_base:None });
            let position = status.warm_lights.then(|| interior_anchor(building.model)).flatten();
            if position.is_some()&&entry.checked_base.is_none_or(|(checked,_)|checked!=scene){
                entry.checked_base=Some((scene,has_authored_light(world,scene)==Some(false)));
            }
            // Exact currently active original base scene; pending LODs are
            // never checked/generated separately. Unknown/future authored
            // lighting is left untouched, not doubled by this owner.
            let position=position.filter(|_|entry.checked_base==Some((scene,true)));
            // No synthetic window emissive or shared material mutation. Use
            // actual authored interior floor bounds & fireplace activity point.
            // On a resource-only rejoin/reinitialisation, adopt the same
            // attached light rather than spawning another. Remove only our
            // own exact-ID children, never authored lighting or effects.
            let owned: Vec<_> = world
                .get::<Children>(root)
                .into_iter()
                .flat_map(|c| c.iter())
                .filter(|&e| world.get::<VillageWarmLight>(e).is_some_and(|l| l.0 == id))
                .collect();
            if let Some(old) = entry.light.filter(|e| !owned.contains(e)) {
                if world
                    .get::<VillageWarmLight>(old)
                    .is_some_and(|l| l.0 == id)
                {
                    let _ = world.despawn(old);
                }
                entry.light = None;
            }
            if let Some(position) = position {
                stats.warm_cabins += 1;
                let valid = |e| {
                    world.get::<PointLight>(e).is_some()
                        && world
                            .get::<Transform>(e)
                            .is_some_and(|t| t.translation == position)
                };
                let keep = entry
                    .light
                    .filter(|e| owned.contains(e) && valid(*e))
                    .or_else(|| owned.iter().copied().find(|&e| valid(e)));
                for e in owned {
                    if Some(e) != keep {
                        let _ = world.despawn(e);
                    }
                }
                entry.light = keep.or_else(|| {
                    Some(
                        world
                            .spawn((
                                Name::new("Confirmed village warm interior"),
                                VillageWarmLight(id),
                                PointLight {
                                    color: Color::srgb(1., 0.74, 0.42),
                                    intensity: 380.,
                                    range: 3.2,
                                    radius: 0.18,
                                    shadow_maps_enabled: false,
                                    ..default()
                                },
                                Transform::from_translation(position),
                                ChildOf(root),
                            ))
                            .id(),
                    )
                });
            } else {
                for e in owned {
                    let _ = world.despawn(e);
                }
                entry.light = None;
            }
        }
        Ok(stats)
    }
}
fn active(world: &World, id: PlacementId, p: DecorPresence) -> bool {
    let id = DecorId::Building(id);
    let (Some(lod), Some(scene)) = (p.visible, p.active_main) else {
        return false;
    };
    if world.get::<DecorIdentity>(p.root).is_none_or(|x| x.0 != id)
        || world
            .get::<DecorCurrentLod>(p.root)
            .is_none_or(|x| x.0 != lod)
        || world.get::<Visibility>(p.root) == Some(&Visibility::Hidden)
    {
        return false;
    }
    let Some(s) = world.get::<DecorScene>(scene) else {
        return false;
    };
    if s.id != id
        || s.lod != lod
        || s.frost
        || world.get::<Visibility>(scene) == Some(&Visibility::Hidden)
    {
        return false;
    }
    let Some(slot) = world.get::<ChildOf>(scene).map(|p| p.parent()) else {
        return false;
    };
    world.get::<DecorBaseSlot>(slot).is_some_and(|x| x.0 == id)
        && world
            .get::<ChildOf>(slot)
            .is_some_and(|x| x.parent() == p.root)
        && world.get::<Visibility>(slot) != Some(&Visibility::Hidden)
}
/// Original shipped cabin GLBs have no KHR punctual lights. This bounded
/// live verification on LOD activation is an additional future-asset guard,
/// not a full scene traversal per presentation frame.
fn has_authored_light(world:&World,scene:Entity)->Option<bool>{
    let mut stack=vec![scene];let mut seen=0usize;
    while let Some(e)=stack.pop(){
        seen+=1;if seen>8192||world.get_entity(e).is_err(){return None;}
        if world.get::<PointLight>(e).is_some()||world.get::<SpotLight>(e).is_some()||world.get::<DirectionalLight>(e).is_some(){return Some(true);}
        if let Some(children)=world.get::<Children>(e){
            if seen+stack.len()+children.len()>8192{return None;}
            stack.extend(children.iter());
        }
    }
    Some(false)
}
fn interior_anchor(model: &str) -> Option<Vec3> {
    let cabin = building_data::CABIN_DATA
        .iter()
        .find(|c| c.model == model)?;
    let floor = cabin.boxes.iter().find(|b| b.name == "Boden")?.bounds;
    // Only actual habitable authored cabins have this activity target;
    // sheds/barns get the restore marker, not invented interior glow.
    let target = cabin.targets.iter().find(|(n, _)| *n == "Kaminplatz")?.1;
    Some(Vec3::new(
        target[0].clamp(floor[0] + 0.45, floor[1] - 0.45),
        floor[3] + 1.45,
        target[2].clamp(floor[4] + 0.45, floor[5] - 0.45),
    ))
}

#[cfg(test)]
mod presentation_tests {
    use super::*;
    use crate::{
        global_decor_stream::DecorLod,
        global_heat::tick_global_heat_with_receipt,
        layout::ForestLayoutSettings,
        preview_economy::ForestEconomy,
        preview_world_placements::place_village,
        progression::{VillageMilestone, VillageStatus},
        terrain::ForestTerrain,
        thaw::FINE_FACE_RESOLUTION,
    };
    use std::path::PathBuf;
    // CPU scene lifecycle fixture uses exact actual authored placement IDs
    // and E244 active/pending hierarchy contract. GPU WorldInstance loading
    // is a separate native gate; no fake claim of GLB scene rendering.
    fn root(world: &mut World, b: &WorldBuilding) -> (Entity, Entity, DecorPresence) {
        let id = DecorId::Building(b.id);
        let r = world
            .spawn((
                DecorIdentity(id),
                DecorCurrentLod(DecorLod::Lod0),
                Transform::IDENTITY,
                Visibility::Inherited,
            ))
            .id();
        let base = world
            .spawn((
                DecorBaseSlot(id),
                Transform::IDENTITY,
                Visibility::Inherited,
                ChildOf(r),
            ))
            .id();
        let scene = scene(world, id, base, DecorLod::Lod0, Visibility::Inherited);
        (
            r,
            base,
            DecorPresence {
                root: r,
                requested: DecorLod::Lod0,
                visible: Some(DecorLod::Lod0),
                active_main: Some(scene),
                active_frost: None,
                pending_main: None,
                pending_frost: None,
            },
        )
    }
    fn scene(w: &mut World, id: DecorId, base: Entity, lod: DecorLod, v: Visibility) -> Entity {
        w.spawn((
            DecorScene {
                id,
                lod,
                frost: false,
            },
            Transform::IDENTITY,
            v,
            ChildOf(base),
        ))
        .id()
    }
    fn count_lights(w: &mut World) -> usize {
        w.query::<(&VillageWarmLight, &PointLight)>()
            .iter(w)
            .count()
    }
    #[test]
    fn true_receipt_authored_cabins_lod_rejoin_and_untouched_village() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = *layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let homebuild = place_village(&layout, &terrain, home.id).unwrap();
        let cabin = homebuild
            .buildings
            .iter()
            .find(|b| interior_anchor(b.model).is_some())
            .unwrap();
        let otherbuild = layout
            .villages()
            .iter()
            .filter(|v| v.id != home.id)
            .find_map(|v| {
                place_village(&layout, &terrain, v.id)
                    .ok()
                    .filter(|p| p.homes > 0)
            })
            .unwrap();
        let other = otherbuild
            .buildings
            .iter()
            .find(|b| interior_anchor(b.model).is_some())
            .unwrap();
        let settings = StorySettings {
            village_region_extra_m: 0.,
            village_milestones: vec![
                VillageMilestone {
                    id: 8,
                    threshold_ppm: 1,
                    status: VillageStatus::LightsOn,
                    reward: 3,
                },
                VillageMilestone {
                    id: 9,
                    threshold_ppm: 8,
                    status: VillageStatus::Habitable,
                    reward: 5,
                },
                VillageMilestone {
                    id: 10,
                    threshold_ppm: 1000000,
                    status: VillageStatus::Restored,
                    reward: 7,
                },
            ],
            planet_completion_reward: 13,
        };
        let mut frost = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let assets = std::env::var_os("FOREST_ASSET_ROOT")
            .map(PathBuf::from)
            .unwrap();
        let mut eco = ForestEconomy::load(&assets, false).unwrap();
        let mut story = GlobalStoryAdapter::new(&layout, &frost, &settings).unwrap();
        let mut presenter = GlobalVillagePresentation::new(&layout, &frost, &settings).unwrap();
        let mut world = World::new();
        let (r, base, mut p) = root(&mut world, cabin);
        let (untouched, _, p_other) = root(&mut world, other);
        let id = DecorId::Building(cabin.id);
        let first = presenter
            .sync_buildings(
                &mut world,
                story.world(),
                [(cabin, p), (other, p_other)],
                |id| story.village(id),
            )
            .unwrap();
        assert_eq!(first.active_buildings, 2);
        assert_eq!(count_lights(&mut world), 0);
        let origin = terrain.ground_position(home.direction).unwrap() + home.direction * 0.35;
        let result = tick_global_heat_with_receipt(
            &terrain,
            &mut frost,
            &mut eco,
            0.15,
            1.,
            true,
            origin,
            -home.direction,
            None,
            |after, r| {
                story.observe_next(after, r).unwrap();
            },
        )
        .unwrap();
        assert_eq!(result.receipts.len(), 1);
        assert!(result.newly_thawed_m2() > 0.0099);
        let before = eco.balance();
        let tick = presenter
            .sync_buildings(
                &mut world,
                story.world(),
                [(cabin, p), (other, p_other)],
                |id| story.village(id),
            )
            .unwrap();
        assert_eq!(tick.warm_cabins, 1);
        assert_eq!(count_lights(&mut world), 1);
        assert_eq!(
            world
                .get::<VillageRestoreStatus>(r)
                .unwrap()
                .presentation
                .progress
                .status,
            VillageStatus::LightsOn
        );
        assert!(
            !world
                .get::<VillageRestoreStatus>(untouched)
                .unwrap()
                .presentation
                .warm_lights
        );
        let light = presenter.applied[&cabin.id].light.unwrap();
        assert_eq!(
            world.get::<Transform>(light).unwrap().translation,
            interior_anchor(cabin.model).unwrap()
        );
        assert_eq!(world.get::<ChildOf>(light).unwrap().parent(), r);
        // A re-created transient presenter sees the same existing light.
        presenter.applied.clear();
        presenter
            .sync_buildings(
                &mut world,
                story.world(),
                [(cabin, p), (other, p_other)],
                |id| story.village(id),
            )
            .unwrap();
        assert_eq!(presenter.applied[&cabin.id].light, Some(light));
        assert_eq!(count_lights(&mut world), 1);
        let pending = scene(&mut world, id, base, DecorLod::Lod1, Visibility::Hidden);
        p.pending_main = Some(pending);
        p.requested = DecorLod::Lod1;
        let unchanged = presenter
            .sync_buildings(
                &mut world,
                story.world(),
                [(cabin, p), (other, p_other)],
                |id| story.village(id),
            )
            .unwrap();
        assert_eq!(unchanged.changed_roots, 0);
        assert_eq!(count_lights(&mut world), 1);
        assert_eq!(presenter.applied[&cabin.id].light, Some(light));
        world.despawn(p.active_main.unwrap());
        world.entity_mut(pending).insert(Visibility::Inherited);
        world.entity_mut(r).insert(DecorCurrentLod(DecorLod::Lod1));
        p.active_main = Some(pending);
        p.visible = Some(DecorLod::Lod1);
        p.pending_main = None;
        presenter
            .sync_buildings(
                &mut world,
                story.world(),
                [(cabin, p), (other, p_other)],
                |id| story.village(id),
            )
            .unwrap();
        assert_eq!(presenter.applied[&cabin.id].light, Some(light));
        assert_eq!(eco.balance(), before);
        let snapshot = story.checkpoint(&frost, eco.area()).unwrap();
        let view =
            GlobalStoryView::from_host_snapshot(&layout, &frost, &settings, snapshot.clone())
                .unwrap();
        let restored =
            GlobalStoryAdapter::restore_host(&layout, &frost, &settings, snapshot, eco.area())
                .unwrap();
        assert_eq!(restored.village(home.id.0), view.village(home.id.0));
        presenter
            .sync_buildings(&mut world, view.world(), [(other, p_other)], |id| {
                view.village(id)
            })
            .unwrap();
        assert_eq!(count_lights(&mut world), 0);
        assert!(world.get::<VillageRestoreStatus>(r).is_none());
        world.despawn(r);
        let (r2, _, p2) = root(&mut world, cabin);
        assert_ne!(r, r2);
        presenter
            .sync_buildings(
                &mut world,
                view.world(),
                [(cabin, p2), (other, p_other)],
                |id| view.village(id),
            )
            .unwrap();
        assert_eq!(count_lights(&mut world), 1);
        assert_eq!(
            world.get::<VillageRestoreStatus>(r2).unwrap().presentation,
            restored.village(home.id.0).unwrap()
        );
        let mut foreign = view.world();
        foreign.seed += 1;
        assert!(
            presenter
                .sync_buildings(&mut world, foreign, [(cabin, p2)], |id| view.village(id))
                .is_err()
        );
        assert_eq!(count_lights(&mut world), 0);
        println!(
            "E248_VILLAGE_RECEIPT seed=42 village={} area={:.9} model={} placement={:?} warm=1 untouched=0 lod_swap_same_light=true rejoin_same_status=true pay_unchanged=true",
            home.id.0,
            eco.area(),
            cabin.model,
            cabin.id
        );
    }
}
