//! E265 read-only globe map/HUD data. E244 layout is immutable, E243 mask
//! is canonical and E248 story owns every progress counter. No renderer,
//! alternate progression, legacy HexId translation, or map-generated payout.
use crate::{
    global_movement::GlobalMovement,
    global_story_adapter::{GlobalStoryAdapter, GlobalStoryView},
    layout::{ForestLayout, RoadSegment, VillageAnchor, VillageId},
    preview_story::{StoryHud, StorySettings, VillagePresentation},
    preview_world_support::NormalHomebasePlan,
    terrain::{ForestTerrain, ForestTerrainSettings, SelectedPlanetRecipe},
    progression::{AreaUnits, ProgressWorldId},
    receipt_regions::RegionPartition,
    thaw::{FrostCell, FrostFace, FrostSurface},
};
use bevy::{math::DVec3, prelude::Resource};

#[path = "world_design.rs"]
pub mod world_design;

// Existing E147 StatusIcon semantic IDs. UI uses its existing theme/variants,
// never a new texture bank or an invented asset path.
pub const MAP_ICON_ID: &str = "nav-map";
pub const HOMEBASE_ICON_ID: &str = "nav-homebase";
pub const FROST_ICON_ID: &str = "ice-snow";
/// Upper bound applies even in a maliciously large requested map; no traversal
/// of fine frost tiles or per-frame allocation proportional to planet area.
pub const MAX_PROBE_SIDE: u16 = 64;
pub const MAX_MAP_PROBES: usize = 6 * (MAX_PROBE_SIDE as usize).pow(2);
const MAX_ROADS: usize = 6 * 128 * 128 * 4;
const MAX_VILLAGES: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapPlayerPose {
    pub direction: DVec3,
    pub heading: DVec3,
}
impl MapPlayerPose {
    /// Call with actual accepted body-space movement, never camera transform.
    pub fn from_movement(movement: &GlobalMovement) -> Result<Self, String> {
        Self::new(movement.direction(), movement.heading())
    }
    /// Verified replica/driver body direction + tangent heading. Reject invalid
    /// values and radial-only headings; rendering origin is deliberately absent.
    pub fn new(direction: DVec3, heading: DVec3) -> Result<Self, String> {
        let d = direction
            .try_normalize()
            .filter(|d| d.is_finite())
            .ok_or("invalid map player direction")?;
        let h = heading
            .try_normalize()
            .filter(|h| h.is_finite())
            .ok_or("invalid map heading")?;
        let tangent = h - d * h.dot(d);
        if tangent.length_squared() < 1e-12 {
            return Err("radial map heading".into());
        }
        Ok(Self {
            direction: d,
            heading: tangent.normalize(),
        })
    }
    fn checked(self) -> Result<Self, String> {
        Self::new(self.direction, self.heading)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapBearing {
    pub target: VillageId,
    /// Shortest geodesic on the immutable reference sphere, not world-space
    /// chord or a guessed walking/road route length.
    pub distance_m: f64,
    /// Relative heading, positive right. None exactly at/antipodal to target,
    /// where no unique direction exists; do not render a misleading arrow.
    pub relative_rad: Option<f64>,
}
/// The actual navigation anchor is not necessarily a story village. Legacy
/// maps retain their original village association; a selected standalone
/// Homebase has no VillageId and cannot award or fake a village milestone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapHomebase {
    pub direction:DVec3,
    pub village:Option<VillageId>,
    pub distance_m:f64,
    pub relative_rad:Option<f64>,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapVillage {
    pub anchor: VillageAnchor,
    pub presentation: VillagePresentation,
    /// Exact existing E248 integer accounting units, not an estimated area
    /// sampled from the map texture or an independently accumulated counter.
    pub remaining: AreaUnits,
    pub bearing: MapBearing,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MapFrostPoint {
    pub cell: FrostCell,
    pub frost: u8,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MapProbeId {
    pub face: FrostFace,
    pub x: u16,
    pub y: u16,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MapFrostProbe {
    pub id: MapProbeId,
    pub direction: DVec3,
    /// EXACT single canonical cell sample. This is not a coarse area coverage
    /// or proof the grid square is clear; small thaw patches can lie between probes.
    pub point: MapFrostPoint,
}
#[derive(Clone, Debug, PartialEq)]
pub struct GlobalMapFrame {
    pub player: MapPlayerPose,
    pub source_sequence: u64,
    pub story: StoryHud,
    pub remaining: AreaUnits,
    pub current_frost: MapFrostPoint,
    pub villages: Vec<MapVillage>,
    pub homebase: MapHomebase,
    /// Nearest village with positive remaining confirmed story area, even
    /// after its restored milestone. Not a claim that the rest of the planet
    /// is already clear: outside-region snow is accounted by planet total.
    pub nearest_remaining_village: Option<MapBearing>,
}
#[derive(Resource)]
pub struct GlobalMapAdapter {
    world: ProgressWorldId,
    radius_m: f64,
    resolution: u32,
    requires_compact:bool,
    selected_recipe: Option<SelectedPlanetRecipe>,
    terrain_settings: ForestTerrainSettings,
    curated: Option<world_design::BoundWorldDesign>,
    road_geometry: Box<[RoadSegment]>,
    villages: Box<[VillageAnchor]>,
    homebase_direction:DVec3,
    homebase_village:Option<VillageId>,
    total: AreaUnits,
    probe_side: u16,
}
impl GlobalMapAdapter {
    /// Construct once per validated frozen world. Road endpoints remain unit
    /// body-space vectors through seam/pole and rebase transitions, just as
    /// the existing 3D planet-map orbit camera expects. No full-size clone per frame.
    pub fn new(
        layout: &ForestLayout,
        surface: &FrostSurface,
        settings: &StorySettings,
        probe_side: u16,
    ) -> Result<Self, String> {
        if probe_side == 0 || probe_side > MAX_PROBE_SIDE {
            return Err("map probe side outside bounded budget".into());
        }
        let selected=layout.selected_planet_recipe();
        if selected.is_some_and(|recipe|surface.face_resolution()!=recipe.face_resolution()||!surface.is_compact()){
            return Err("selected map needs its actual compact frost raster".into());
        }
        if layout.roads().len() > MAX_ROADS || layout.villages().len() > MAX_VILLAGES {
            return Err("map layout exceeds bounded geometry budget".into());
        }
        let partition =
            RegionPartition::from_layout(layout, surface, settings.village_region_extra_m)
                .map_err(|e| format!("{e:?}"))?;
        let mut villages = layout.villages().to_vec();
        villages.sort_by_key(|v| v.id);
        if villages.iter().filter(|v| v.is_homebase).count() != 1
            || villages.windows(2).any(|p| p[0].id == p[1].id)
        {
            return Err("invalid unique homebase/village anchors".into());
        }
        let mut roads = layout.roads().to_vec();
        roads.sort_by_key(|r| r.id);
        if roads.windows(2).any(|p| p[0].id == p[1].id) {
            return Err("duplicate actual road ID".into());
        }
        let base=*villages.iter().find(|v|v.is_homebase).ok_or("missing verified home village")?;
        // Presentation-only: failure to bind the exact embedded design must
        // never stop a valid game/save from opening or attach partial labels.
        let curated=match world_design::bind_embedded(selected,partition.world().seed,layout.radius_m(),layout.terrain_settings(),&villages) {
            Ok(v)=>v,
            Err(err)=>{eprintln!("WORLD_DESIGN_REJECTED seed={} {err}",partition.world().seed);None}
        };
        Ok(Self {
            world: partition.world(),
            radius_m: layout.radius_m(),
            resolution: surface.face_resolution(),
            requires_compact:selected.is_some(),
            selected_recipe: selected,
            terrain_settings: layout.terrain_settings(),
            curated,
            road_geometry: roads.into_boxed_slice(),
            villages: villages.into_boxed_slice(),
            homebase_direction:base.direction,homebase_village:Some(base.id),
            total: partition.planet_total_units(),
            probe_side,
        })
    }
    /// The caller must pass the actual selected and owner-bound frozen plan,
    /// not a second candidate placement. Keep the existing story partition
    /// and all of its original village identities unchanged.
    pub fn new_with_normal_homebase(layout:&ForestLayout,terrain:&ForestTerrain,surface:&FrostSurface,
        settings:&StorySettings,probe_side:u16,plan:&NormalHomebasePlan)->Result<Self,String>{
        let direction=normal_homebase_direction(layout,terrain,plan)?;
        let mut map=Self::new(layout,surface,settings,probe_side)?;
        map.homebase_direction=direction;map.homebase_village=None;
        Ok(map)
    }
    /// Optional display labels installed once after constructing the map from
    /// the actual frozen layout and frost profile. Never changes the map world,
    /// original anchor geometry, the detached NormalHomebase marker, or story.
    /// Foreign selected/legacy worlds have no curated labels, by design.
    pub fn attach_world_design(&mut self, design: &world_design::WorldDesign) -> Result<bool, String> {
        if self.curated.is_some() {
            return Err("world design metadata is already bound".into());
        }
        self.curated = design.bind(self.selected_recipe, self.world.seed, self.radius_m,
            self.terrain_settings, &self.villages)?;
        Ok(self.curated.is_some())
    }
    pub fn world_design(&self) -> Option<&world_design::BoundWorldDesign> {
        self.curated.as_ref()
    }
    pub fn village_design(&self, id: VillageId) -> Option<&world_design::VillageDesign> {
        self.world_design()?.village(id)
    }
    pub fn homebase_direction(&self)->DVec3{self.homebase_direction}
    pub fn homebase_village(&self)->Option<VillageId>{self.homebase_village}
    #[cfg(test)]
    pub(crate) fn detached_marker_fixture(&mut self,direction:DVec3){
        // Presentation-only fixture. The production constructor accepts only
        // a real matching NormalHomebasePlan, never a free navigation anchor.
        assert!(direction.is_finite()&&direction.is_normalized());
        self.homebase_direction=direction;self.homebase_village=None;
    }
    pub fn world(&self) -> ProgressWorldId {
        self.world
    }
    pub fn roads(&self) -> &[RoadSegment] {
        &self.road_geometry
    }
    pub fn villages(&self) -> &[VillageAnchor] {
        &self.villages
    }
    pub(crate) fn surface_profile(&self, surface: &FrostSurface) -> Result<(), String> {
        if self.radius_m.to_bits() != surface.radius_m().to_bits()
            || self.resolution != surface.face_resolution()
            || self.requires_compact&&!surface.is_compact()
        {
            return Err("foreign map frost profile".into());
        }
        Ok(())
    }
    pub fn frost_point(
        &self,
        surface: &FrostSurface,
        direction: DVec3,
    ) -> Result<MapFrostPoint, String> {
        self.surface_profile(surface)?;
        let cell = surface
            .cell_at(direction)
            .ok_or("invalid map probe direction")?;
        let frost = surface
            .frost_cell(cell)
            .ok_or("invalid canonical map frost cell")?;
        Ok(MapFrostPoint { cell, frost })
    }
    /// Call at the existing map refresh cadence while the map is open. Cost is
    /// strictly 6*side² point queries, independent of fine map tile count.
    pub fn frost_probes(&self, surface: &FrostSurface) -> Result<Vec<MapFrostProbe>, String> {
        self.surface_profile(surface)?;
        let n = self.probe_side;
        let mut out = Vec::with_capacity(6 * usize::from(n).pow(2));
        for face in FrostFace::ALL {
            for y in 0..n {
                for x in 0..n {
                    let uv = |i: u16| 2. * (f64::from(i) + 0.5) / f64::from(n) - 1.;
                    let direction = face.direction(uv(x), uv(y));
                    out.push(MapFrostProbe {
                        id: MapProbeId { face, x, y },
                        direction,
                        point: self.frost_point(surface, direction)?,
                    });
                }
            }
        }
        Ok(out)
    }
    /// Read from the same authoritative frost + story frontier published by
    /// the session after host receipt callbacks (E249 validates atomic restore).
    pub fn host_frame(
        &self,
        surface: &FrostSurface,
        story: &GlobalStoryAdapter,
        player: MapPlayerPose,
    ) -> Result<GlobalMapFrame, String> {
        self.frame(
            surface,
            player,
            story.world(),
            story.last_source_sequence(),
            |d| story.hud(d),
            |id| story.village(id),
        )
    }
    /// Read-only accepted guest story snapshot and paired replica frost. Never
    /// feed pending local prediction or a host's unpaired snapshot to this UI.
    pub fn guest_frame(
        &self,
        surface: &FrostSurface,
        story: &GlobalStoryView,
        player: MapPlayerPose,
    ) -> Result<GlobalMapFrame, String> {
        if self.homebase_village.is_none(){return Err("selected normal Homebase map is not authenticated for Guest".into());}
        self.frame(
            surface,
            player,
            story.world(),
            story.last_source_sequence(),
            |d| story.hud(d),
            |id| story.village(id),
        )
    }
    fn frame(
        &self,
        surface: &FrostSurface,
        player: MapPlayerPose,
        world: ProgressWorldId,
        source_sequence: u64,
        hud: impl FnOnce(DVec3) -> StoryHud,
        village: impl Fn(u32) -> Option<VillagePresentation>,
    ) -> Result<GlobalMapFrame, String> {
        self.surface_profile(surface)?;
        if world != self.world {
            return Err("foreign confirmed map story".into());
        }
        let player = player.checked()?;
        let story = hud(player.direction);
        if story.world != self.world
            || story.planet_total != self.total
            || story.villages_total != self.villages.len()
        {
            return Err("map story geometry mismatch".into());
        }
        let remaining = remaining(story.planet_total, story.planet_thawed)?;
        let current_frost = self.frost_point(surface, player.direction)?;
        let mut villages = Vec::with_capacity(self.villages.len());
        for &anchor in &self.villages {
            let presentation = village(anchor.id.0).ok_or("missing canonical village story")?;
            if presentation.progress.id != anchor.id.0 {
                return Err("wrong canonical village ID".into());
            }
            villages.push(MapVillage {
                anchor,
                presentation,
                remaining: remaining_area(presentation)?,
                bearing: bearing(player, anchor, self.radius_m),
            });
        }
        let village_remaining=villages.iter().try_fold(0u64,|sum,v|sum.checked_add(v.remaining.0))
            .ok_or("map village remaining area overflow")?;
        if story.planet_restored!=(remaining==AreaUnits::ZERO)||village_remaining>remaining.0
            ||villages.iter().filter(|v| v.presentation.restored).count() != story.villages_restored
            || story
                .nearby
                .is_some_and(|p| !villages.iter().any(|v| v.presentation == p))
        {
            return Err("inconsistent map story status".into());
        }
        let (distance_m,relative_rad)=point_bearing(player,self.homebase_direction,self.radius_m);
        let homebase=MapHomebase{direction:self.homebase_direction,village:self.homebase_village,distance_m,relative_rad};
        let nearest_remaining_village = villages
            .iter()
            .filter(|v| v.remaining != AreaUnits::ZERO)
            .map(|v| v.bearing)
            .min_by(|a, b| {
                a.distance_m
                    .total_cmp(&b.distance_m)
                    .then_with(|| a.target.cmp(&b.target))
            });
        Ok(GlobalMapFrame {
            player,
            source_sequence,
            story,
            remaining,
            current_frost,
            villages,
            homebase,
            nearest_remaining_village,
        })
    }
}
/// One immutable actual plan origin, also usable by the HUD if its optional
/// map raster cannot be created. In normal selection a missing proof is an
/// error, not permission to fall back to the old village marker.
pub fn normal_homebase_direction(layout:&ForestLayout,terrain:&ForestTerrain,plan:&NormalHomebasePlan)->Result<DVec3,String>{
    if !plan.matches(terrain,layout){return Err("selected normal Homebase does not match frozen map terrain/layout".into());}
    plan.base().frame.origin.try_normalize().filter(|d|d.is_finite()&&d.is_normalized())
        .ok_or_else(||"invalid selected normal Homebase origin".into())
}
fn remaining(total: AreaUnits, thawed: AreaUnits) -> Result<AreaUnits, String> {
    total
        .0
        .checked_sub(thawed.0)
        .map(AreaUnits)
        .ok_or_else(|| "confirmed thaw exceeds total area".into())
}
fn remaining_area(v: VillagePresentation) -> Result<AreaUnits, String> {
    remaining(v.progress.total_area, v.progress.thawed_area)
}
fn bearing(player: MapPlayerPose, anchor: VillageAnchor, radius: f64) -> MapBearing {
    let (distance_m,relative_rad)=point_bearing(player,anchor.direction,radius);
    MapBearing{target:anchor.id,distance_m,relative_rad}
}
fn point_bearing(player:MapPlayerPose,direction:DVec3,radius:f64)->(f64,Option<f64>){
    let arc = player
        .direction
        .cross(direction)
        .length()
        .atan2(player.direction.dot(direction));
    let tangent = direction - player.direction * direction.dot(player.direction);
    let relative_rad = (tangent.length_squared() > 1e-20).then(|| {
        let right = player.heading.cross(player.direction);
        tangent.dot(right).atan2(tangent.dot(player.heading))
    });
    (arc*radius,relative_rad)
}

#[cfg(test)]
mod map_tests {
    use super::*;
    use crate::{
        global_heat::tick_global_heat_with_receipt,
        global_movement::{MovementInput, MovementSettings},
        layout::ForestLayoutSettings,
        preview_economy::ForestEconomy,
        preview_world_support::WorldSupport,
        progression::{VillageMilestone, VillageStatus},
        terrain::ForestTerrain,
        thaw::FINE_FACE_RESOLUTION,
    };
    use std::{collections::BTreeSet, path::PathBuf};
    fn settings() -> StorySettings {
        StorySettings {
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
                    threshold_ppm: 1_000_000,
                    status: VillageStatus::Restored,
                    reward: 7,
                },
            ],
            planet_completion_reward: 13,
        }
    }
    #[test]
    fn real_map_confirmed_receipt_movement_guest_rejoin_and_bounded_probes() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = *layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let mut frost = FrostSurface::new(2000., FINE_FACE_RESOLUTION).unwrap();
        let settings = settings();
        let mut story = GlobalStoryAdapter::new(&layout, &frost, &settings).unwrap();
        let adapter = GlobalMapAdapter::new(&layout, &frost, &settings, 17).unwrap();
        assert_eq!(adapter.roads(), layout.roads());
        assert_eq!(adapter.villages().len(), layout.villages().len());
        let road_ptr = adapter.roads().as_ptr();
        assert_eq!(
            adapter
                .roads()
                .iter()
                .map(|r| r.id)
                .collect::<BTreeSet<_>>()
                .len(),
            adapter.roads().len()
        );
        let seams = adapter
            .roads()
            .iter()
            .filter(|r| frost.cell_at(r.start).unwrap().face != frost.cell_at(r.end).unwrap().face)
            .count();
        assert!(seams > 0);
        let movement_settings = MovementSettings {
            walk_speed_m_s: 3.5,
            sprint_speed_m_s: 6.,
            crouch_speed_m_s: 1.5,
            stand_eye_m: 1.68,
            crouch_eye_m: 0.43,
            stand_body_m: 1.74,
            crouch_body_m: 0.65,
            gravity_m_s2: 9.81,
            jump_speed_m_s: 4.5,
            step_height_m: 0.25,
            max_dt_s: 0.2,
            max_substep_s: 0.025,
            max_substep_distance_m: 0.1,
            max_pitch_rad: 1.35,
            swim: None,
        };
        let support = WorldSupport::default();
        let mut movement = GlobalMovement::new(
            &terrain,
            &support,
            home.direction,
            home.access_heading,
            0.,
            &movement_settings,
        )
        .unwrap();
        let pose = MapPlayerPose::from_movement(&movement).unwrap();
        let first = adapter.host_frame(&frost, &story, pose).unwrap();
        assert_eq!(first.story.planet_thawed, AreaUnits::ZERO);
        assert_eq!(first.remaining, first.story.planet_total);
        assert_eq!(first.current_frost.frost, 255);
        assert_eq!(first.homebase.village, Some(home.id));
        assert_eq!(first.homebase.direction,home.direction);
        assert!(first.homebase.distance_m < 1e-8);
        assert_eq!(first.homebase.relative_rad, None);
        assert_eq!(first.story.nearby.unwrap().progress.id, home.id.0);
        let assets = PathBuf::from(std::env::var_os("FOREST_ASSET_ROOT").unwrap());
        let mut eco = ForestEconomy::load(&assets, false).unwrap();
        let origin = terrain.ground_position(home.direction).unwrap() + home.direction * 0.35;
        let heat = tick_global_heat_with_receipt(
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
        assert_eq!(heat.receipts.len(), 1);
        assert!(heat.newly_thawed_m2() > 0.);
        let next = adapter.host_frame(&frost, &story, pose).unwrap();
        assert_eq!(next.source_sequence, 1);
        assert_eq!(next.story, story.hud(pose.direction));
        assert_eq!(
            next.remaining.0 + next.story.planet_thawed.0,
            next.story.planet_total.0
        );
        assert!((next.story.planet_thawed.as_m2() - eco.area()).abs() < 2e-6);
        assert!(next.remaining < first.remaining);
        assert_eq!(
            next.current_frost.frost,
            frost.frost_at(pose.direction).unwrap()
        );
        let hometown = next
            .villages
            .iter()
            .find(|v| v.anchor.id == home.id)
            .unwrap();
        assert_eq!(
            hometown.presentation.progress.status,
            VillageStatus::LightsOn
        );
        assert!(hometown.presentation.warm_lights);
        assert!(hometown.remaining < hometown.presentation.progress.total_area);
        assert!(
            next.villages
                .iter()
                .filter(|v| v.anchor.id != home.id)
                .all(|v| v.presentation.progress.thawed_area == AreaUnits::ZERO)
        );
        // Turning/pitch via actual movement updates map heading only, no camera
        // origin in adapter. Rebase cannot regenerate roads or alter area.
        movement
            .step(
                &terrain,
                &support,
                &movement_settings,
                MovementInput {
                    yaw_rad: 0.7,
                    pitch_rad: 0.25,
                    ..Default::default()
                },
                0.05,
                |_, _| false,
            )
            .unwrap();
        let turned = adapter
            .host_frame(
                &frost,
                &story,
                MapPlayerPose::from_movement(&movement).unwrap(),
            )
            .unwrap();
        assert!(turned.player.heading.distance(next.player.heading) > 0.1);
        assert_eq!(turned.story, next.story);
        assert_eq!(turned.current_frost, next.current_frost);
        movement
            .step(
                &terrain,
                &support,
                &movement_settings,
                MovementInput {
                    forward: 1.,
                    ..Default::default()
                },
                0.1,
                |_, _| false,
            )
            .unwrap();
        let moved = adapter
            .host_frame(
                &frost,
                &story,
                MapPlayerPose::from_movement(&movement).unwrap(),
            )
            .unwrap();
        assert!(moved.player.direction.distance(turned.player.direction) > 1e-6);
        assert!(moved.homebase.distance_m > 0.);
        assert_eq!(moved.story.planet_thawed, next.story.planet_thawed);
        assert_eq!(adapter.roads().as_ptr(), road_ptr);
        // Real atomic snapshot restored independently: same data for guest.
        let saved = story.checkpoint(&frost, eco.area()).unwrap();
        let replayed = FrostSurface::from_snapshot(frost.snapshot()).unwrap();
        let guest =
            GlobalStoryView::from_host_snapshot(&layout, &replayed, &settings, saved.clone())
                .unwrap();
        let restored =
            GlobalStoryAdapter::restore_host(&layout, &replayed, &settings, saved, eco.area())
                .unwrap();
        let guest_moved = adapter
            .guest_frame(&replayed, &guest, moved.player)
            .unwrap();
        assert_eq!(
            guest_moved,
            adapter
                .host_frame(&replayed, &restored, moved.player)
                .unwrap()
        );
        assert_eq!(guest_moved.story, moved.story);
        assert_eq!(guest_moved.current_frost, moved.current_frost);
        let probes = adapter.frost_probes(&replayed).unwrap();
        assert_eq!(probes.len(), 6 * 17 * 17);
        assert!(probes.len() <= MAX_MAP_PROBES);
        assert_eq!(
            probes.iter().map(|p| p.id).collect::<BTreeSet<_>>().len(),
            probes.len()
        );
        assert!(
            probes
                .iter()
                .all(|p| p.point.frost == frost.frost_at(p.direction).unwrap())
        );
        assert_eq!(probes, adapter.frost_probes(&frost).unwrap());
        for dir in [
            DVec3::Y,
            DVec3::NEG_Y,
            DVec3::new(1., 1., 0.).normalize(),
            DVec3::new(-1., 1., -1.).normalize(),
        ] {
            let p = adapter.frost_point(&frost, dir).unwrap();
            assert_eq!(p.cell, frost.cell_at(dir).unwrap());
        }
        let foreign_surface = FrostSurface::new(1000., FINE_FACE_RESOLUTION).unwrap();
        assert!(
            adapter
                .guest_frame(&foreign_surface, &guest, moved.player)
                .is_err()
        );
        assert!(MapPlayerPose::new(DVec3::Y, DVec3::Y).is_err());
        assert!(MapPlayerPose::new(DVec3::ZERO, DVec3::X).is_err());
        println!(
            "E265_MAP_REAL seed=42 roads={} seams={} villages={} exact_story_area={:.9} actual_paid_area={:.9} probes={} stable_road_buffer=true guest_host_same=true",
            adapter.roads().len(),
            seams,
            adapter.villages().len(),
            next.story.planet_thawed.as_m2(),
            eco.area(),
            probes.len()
        );
    }
    #[test]
    fn real_second_seed_identity_poles_and_antipodes() {
        let terrain = ForestTerrain::new(17, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let mut frost = FrostSurface::new(2000., 2048).unwrap();
        let mut settings = settings();
        // Actual game milestone (98%), independent from complete thaw.
        settings.village_milestones.last_mut().unwrap().threshold_ppm=980_000;
        let mut story = GlobalStoryAdapter::new(&layout, &frost, &settings).unwrap();
        let adapter = GlobalMapAdapter::new(&layout, &frost, &settings, 64).unwrap();
        assert_eq!(adapter.frost_probes(&frost).unwrap().len(), MAX_MAP_PROBES);
        assert!(GlobalMapAdapter::new(&layout, &frost, &settings, MAX_PROBE_SIDE + 1).is_err());
        for dir in [DVec3::Y, DVec3::NEG_Y, DVec3::new(1., 1., 1.).normalize()] {
            let pose = MapPlayerPose::new(dir, DVec3::X).unwrap();
            let frame = adapter.host_frame(&frost, &story, pose).unwrap();
            assert!(
                frame
                    .villages
                    .iter()
                    .all(|v| v.bearing.distance_m.is_finite()
                        && v.bearing.relative_rad.is_none_or(f64::is_finite))
            );
            assert_eq!(frame.story.planet_thawed, AreaUnits::ZERO);
        }
        let home = *layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let opposite = MapPlayerPose::new(-home.direction, home.access_heading).unwrap();
        let frame = adapter.host_frame(&frost, &story, opposite).unwrap();
        assert!((frame.homebase.distance_m - 2000. * std::f64::consts::PI).abs() < 1e-8);
        assert_eq!(frame.homebase.relative_rad, None);
        let foreign = ProgressWorldId {
            seed: 42,
            ..story.world()
        };
        assert!(
            adapter
                .frame(
                    &frost,
                    opposite,
                    foreign,
                    0,
                    |d| story.hud(d),
                    |id| story.village(id)
                )
                .is_err()
        );
        let (delta, before) = frost
            .apply_disc_with_before(home.direction, home.clearing_radius_m + 4., 250)
            .unwrap();
        let event = story.accept_host_delta(1, &frost, &delta, &before).unwrap();
        assert_eq!(event.new_rewards.len(), 3);
        let home_pose=MapPlayerPose::new(home.direction,home.access_heading).unwrap();
        let partial=adapter.host_frame(&frost,&story,home_pose).unwrap();
        let home_partial=partial.villages.iter().find(|v|v.anchor.id==home.id).unwrap();
        assert!(home_partial.presentation.restored&&home_partial.remaining>AreaUnits::ZERO);
        assert_eq!(partial.nearest_remaining_village.unwrap().target,home.id);
        assert!(!partial.story.planet_restored);
        // Actual confirmed guest read retains the same restored-but-not-clear target.
        let snapshot=story.checkpoint(&frost,frost.thawed_area_m2()).unwrap();
        let replica=FrostSurface::from_snapshot(frost.snapshot()).unwrap();
        let guest=GlobalStoryView::from_host_snapshot(&layout,&replica,&settings,snapshot).unwrap();
        assert_eq!(adapter.guest_frame(&replica,&guest,home_pose).unwrap(),partial);
        // Finish only the existing remaining five frost levels, no new reward.
        let (delta,before)=frost.apply_disc_with_before(home.direction,home.clearing_radius_m+4.,5).unwrap();
        let event=story.accept_host_delta(2,&frost,&delta,&before).unwrap();
        assert!(event.new_rewards.is_empty());
        let after = adapter
            .host_frame(
                &frost,
                &story,
                MapPlayerPose::new(home.direction, home.access_heading).unwrap(),
            )
            .unwrap();
        let village = after
            .villages
            .iter()
            .find(|v| v.anchor.id == home.id)
            .unwrap();
        assert!(village.presentation.restored);
        assert_eq!(village.remaining, AreaUnits::ZERO);
        assert_eq!(after.story.villages_restored, 1);
        assert_ne!(after.nearest_remaining_village.unwrap().target, home.id);
        assert!(!after.story.planet_restored);
        println!(
            "E265_MAP_POLES seed=17 max_probes={} antipode_no_arrow=true wrong_world_refused=true",
            MAX_MAP_PROBES
        );
    }
}


#[cfg(test)]
mod e289_selected_map_source_tests{
    use super::*;
    use crate::{layout::ForestLayoutSettings,terrain::{ForestTerrainSettings,SelectedPlanetRecipe,biome::BIOME_RECIPE_VERSION},
        thaw::{FINE_FACE_RESOLUTION,SMALL_FACE_RESOLUTION}};
    #[test]
    fn selected_layout_rejects_foreign_raster_and_legacy_storage_before_probing(){
        // Standalone map contract harnesses deliberately do not depend on
        // the save adapter. Use a valid selected sampler marker fixture.
        let l=ForestLayoutSettings{graph_face_side:32,village_count:8,additional_links:2,..ForestLayoutSettings::default()};
        let recipe=SelectedPlanetRecipe{size_id:0,version:1,face_resolution:SMALL_FACE_RESOLUTION,graph_face_side:l.graph_face_side,
            village_count:l.village_count,additional_links:l.additional_links,vegetation_subdivisions:l.vegetation_subdivisions,
            biome_version:BIOME_RECIPE_VERSION};
        let terrain=ForestTerrain::with_selected_recipe(42,1000.,ForestTerrainSettings::default(),recipe).unwrap();
        let layout=ForestLayout::new(&terrain,l).unwrap();
        let settings=StorySettings{village_region_extra_m:0.,village_milestones:Vec::new(),planet_completion_reward:0};
        let wrong=FrostSurface::new_compact(terrain.radius_m(),FINE_FACE_RESOLUTION).unwrap();
        let same_legacy=FrostSurface::new(terrain.radius_m(),SMALL_FACE_RESOLUTION).unwrap();
        assert!(GlobalMapAdapter::new(&layout,&wrong,&settings,4).is_err());
        assert!(GlobalMapAdapter::new(&layout,&same_legacy,&settings,4).is_err());
    }
}

#[cfg(test)]
mod curated_atlas_map_tests {
    use super::*;
    use crate::{layout::ForestLayoutSettings, progression::{VillageMilestone,VillageStatus}, terrain::biome::BIOME_RECIPE_VERSION, thaw::SMALL_FACE_RESOLUTION};
    use std::fmt::Write;
    #[test]
    fn curated_names_leave_real_map_story_frost_and_anchors_unchanged() {
        let settings = ForestLayoutSettings { graph_face_side:28, village_count:6, additional_links:2, ..ForestLayoutSettings::default() };
        let recipe = SelectedPlanetRecipe { size_id:0,version:1,face_resolution:SMALL_FACE_RESOLUTION,
            graph_face_side:settings.graph_face_side,village_count:settings.village_count,additional_links:settings.additional_links,
            vegetation_subdivisions:settings.vegetation_subdivisions,biome_version:BIOME_RECIPE_VERSION };
        let terrain = ForestTerrain::with_selected_recipe(42,1000.,ForestTerrainSettings::default(),recipe).unwrap();
        let layout = ForestLayout::new(&terrain,settings).unwrap();
        let frost = FrostSurface::new_compact(terrain.radius_m(),SMALL_FACE_RESOLUTION).unwrap();
        let settings = StorySettings { village_region_extra_m:0., village_milestones:vec![VillageMilestone { id:1, threshold_ppm:1_000_000, status:VillageStatus::Restored,reward:1 }],planet_completion_reward:1 };
        let story = GlobalStoryAdapter::new(&layout,&frost,&settings).unwrap();
        let mut adapter = GlobalMapAdapter::new(&layout,&frost,&settings,4).unwrap();
        assert_eq!(adapter.world_design().unwrap().title(),"Funkeltau");
        assert_eq!(adapter.world_design().unwrap().landmarks().len(),7);
        assert_eq!(adapter.village_design(VillageId(121)).unwrap().name,"Sonnenquell");
        // Test-only remove the auto-initialized labels to compare the original
        // map-frame and deliberately exercise rejections for external fixtures.
        let embedded=adapter.curated.take().unwrap();
        assert_eq!(embedded.villages().len(),6);
        let home = *layout.villages().iter().find(|v|v.is_homebase).unwrap();
        let pose = MapPlayerPose::new(home.direction,home.access_heading).unwrap();
        let before = adapter.host_frame(&frost,&story,pose).unwrap();
        let roads = adapter.roads().as_ptr();
        let villages = adapter.villages().as_ptr();
        let probes = adapter.frost_probes(&frost).unwrap();
        let mut source = "version = 1\nsize = \"small\"\nseed = 42\nradius_m = 1000.0\nvillage_count = 6\ntitle = \"Fixture\"\ntheme = \"Read-only labels\"\n".to_owned();
        for v in layout.villages(){writeln!(source,"\n[[villages]]\nid = {}\nname = \"Place {}\"\nrole = \"{}\"\ndescription = \"Presentation only\"",v.id.0,v.id.0,if v.is_homebase{"homebase"}else{"forest"}).unwrap();}
        let wrong = world_design::WorldDesign::from_toml(&source.replace("seed = 42","seed = 43")).unwrap();
        assert!(!adapter.attach_world_design(&wrong).unwrap());
        assert!(adapter.world_design().is_none());
        let applicable_bad = world_design::WorldDesign::from_toml(&source.replace("radius_m = 1000.0","radius_m = 1001.0")).unwrap();
        assert!(adapter.attach_world_design(&applicable_bad).is_err());
        assert!(adapter.world_design().is_none());
        let d = world_design::WorldDesign::from_toml(&source).unwrap();
        assert!(adapter.attach_world_design(&d).unwrap());
        let named = adapter.village_design(home.id).unwrap();
        assert_eq!(named.direction,home.direction);
        assert!(named.is_generated_home);
        assert_eq!(adapter.roads().as_ptr(),roads);
        assert_eq!(adapter.villages().as_ptr(),villages);
        assert_eq!(adapter.homebase_village(),Some(home.id));
        assert_eq!(adapter.homebase_direction(),home.direction);
        assert_eq!(adapter.frost_probes(&frost).unwrap(),probes);
        assert_eq!(adapter.host_frame(&frost,&story,pose).unwrap(),before);
        assert!(adapter.attach_world_design(&d).is_err());
        assert_eq!(adapter.world_design().unwrap().title(),"Fixture");
    }
}
