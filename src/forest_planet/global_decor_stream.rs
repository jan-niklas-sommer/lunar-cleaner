//! E244 deterministic body-space decor residency. The entities are owned by
//! the caller; this module selects immutable world anchors and returns only
//! identity/LOD differences. A render origin rebase is not a despawn event.
use crate::layout::{
    ForestLayout, ForestLayoutSettings, RoadId, RoadSegment, VegetationAnchor, VegetationId,
    VillageId,
};
use crate::preview_global_layout::{PatchBasis, PatchBounds, project_residency_vegetation};
use crate::preview_world_placements::{
    PlacementId, VillageBuildings, WorldBuilding, place_village,
};
use crate::terrain::{ForestTerrain, ForestTerrainSettings, SelectedPlanetRecipe};

/// Existing certified native HD peer authority envelope, not a new physics value.
/// Larger separations require independent optical/contact and multi-chart proof.
pub(crate) const SPLIT_NEAR_OBSERVER_M: f64 = 10.;
use bevy::math::DVec3;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum DecorId {
    Vegetation(VegetationId),
    Building(PlacementId),
    Road(RoadId),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum DecorLod {
    Lod0,
    Lod1,
    Lod2,
}
#[derive(Clone, Debug, PartialEq)]
pub enum DecorAnchor {
    Vegetation(VegetationAnchor),
    Building(WorldBuilding),
    Road(RoadSegment),
}
impl DecorAnchor {
    pub fn id(&self) -> DecorId {
        match self {
            Self::Vegetation(v) => DecorId::Vegetation(v.id),
            Self::Building(b) => DecorId::Building(b.id),
            Self::Road(r) => DecorId::Road(r.id),
        }
    }
}
#[derive(Clone, Debug, PartialEq)]
pub struct DecorResident {
    pub anchor: DecorAnchor,
    pub lod: DecorLod,
}
impl DecorResident {
    pub fn id(&self) -> DecorId {
        self.anchor.id()
    }
}

/// All distances/capacity supplied by the caller's frozen streaming profile;
/// no asset-specific generation or production balance constants.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecorBand {
    pub enter_m: f64,
    pub exit_m: f64,
    pub lod0_m: f64,
    pub lod1_m: f64,
    pub lod_hysteresis_m: f64,
    pub max_resident: usize,
}
impl DecorBand {
    fn validate(self, radius: f64) -> bool {
        [
            self.enter_m,
            self.exit_m,
            self.lod0_m,
            self.lod1_m,
            self.lod_hysteresis_m,
        ]
        .into_iter()
        .all(f64::is_finite)
            && self.lod0_m > 0.
            && self.lod_hysteresis_m > 0.
            && self.lod0_m > self.lod_hysteresis_m
            && self.lod1_m - self.lod0_m > 2. * self.lod_hysteresis_m
            && self.enter_m > self.lod1_m + self.lod_hysteresis_m
            && self.exit_m > self.enter_m
            && self.exit_m < radius * std::f64::consts::FRAC_PI_4
            && self.max_resident > 0
    }
    fn limit(self, was_resident: bool) -> f64 {
        if was_resident {
            self.exit_m
        } else {
            self.enter_m
        }
    }
    fn lod(self, d: f64, old: Option<DecorLod>) -> DecorLod {
        let h = self.lod_hysteresis_m;
        match old {
            Some(DecorLod::Lod0) if d <= self.lod0_m + h => DecorLod::Lod0,
            Some(DecorLod::Lod2) if d >= self.lod1_m - h => DecorLod::Lod2,
            Some(DecorLod::Lod1) if d >= self.lod0_m - h && d <= self.lod1_m + h => DecorLod::Lod1,
            _ if d <= self.lod0_m => DecorLod::Lod0,
            _ if d <= self.lod1_m => DecorLod::Lod1,
            _ => DecorLod::Lod2,
        }
    }
    fn rank(self, d: f64, existing: bool) -> f64 {
        d - if existing {
            (self.exit_m - self.enter_m).min(self.lod_hysteresis_m)
        } else {
            0.
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DecorSettings {
    pub vegetation: DecorBand,
    pub roads: DecorBand,
    /// A village is resident as a group; max_resident limits villages, not
    /// individual buildings. All authored buildings and their shared support
    /// geometry travel together (currently 3 homes + 1 outbuilding per site).
    pub villages: DecorBand,
    /// Skip selection until this body-space movement, independent of render
    /// origin. Zero permits updates for any nonzero movement.
    pub refresh_distance_m: f64,
}
impl DecorSettings {
    /// Existing sphere preview distances and 500-plant budget, with explicit
    /// residency/LOD hysteresis instead of respawning the patch every 60m.
    /// The caller can freeze a different world profile deliberately.
    pub fn globe_preview() -> Self {
        let vegetation = DecorBand {
            enter_m: 140.,
            exit_m: 160.,
            lod0_m: 16.,
            lod1_m: 45.,
            lod_hysteresis_m: 3.,
            max_resident: 500,
        };
        Self {
            vegetation,
            roads: DecorBand {
                max_resident: 64,
                ..vegetation
            },
            villages: DecorBand {
                lod0_m: 45.,
                lod1_m: 90.,
                lod_hysteresis_m: 6.,
                max_resident: 4,
                ..vegetation
            },
            refresh_distance_m: 1.5,
        }
    }
    /// Stable caller-owned road/habitat patch may remain anchored while the
    /// observer travels inside half the smallest residency margin.
    pub fn presentation_margin_m(self) -> f64 {
        [self.vegetation, self.roads, self.villages]
            .into_iter()
            .map(|band| 0.5 * (band.exit_m - band.enter_m))
            .fold(f64::INFINITY, f64::min)
    }
    pub fn presentation_extent_m(self, radius: f64) -> f64 {
        let exit = [self.vegetation, self.roads, self.villages]
            .into_iter()
            .map(|b| b.exit_m)
            .fold(0., f64::max);
        radius * ((exit + self.presentation_margin_m()) / radius).tan() + 0.001
    }
    fn validate(self, radius: f64) -> bool {
        self.refresh_distance_m.is_finite()
            && self.refresh_distance_m >= 0.
            && [self.vegetation, self.roads, self.villages]
                .into_iter()
                .all(|b| {
                    b.validate(radius)
                        && self.refresh_distance_m
                            <= 0.5 * (b.exit_m - b.enter_m).min(b.lod_hysteresis_m)
                })
    }
}
#[derive(Clone, Debug, Default)]
pub struct DecorDelta {
    pub added: Vec<DecorResident>,
    pub removed: Vec<DecorId>,
    /// Same anchor ID, only select new mesh LOD. Do not respawn the root,
    /// recreate frost attachment IDs, or reset local thaw animation.
    pub lod_changed: Vec<DecorResident>,
    /// Load/unload collision together with the corresponding building roots.
    pub loaded_villages: Vec<VillageBuildings>,
    pub unloaded_villages: Vec<VillageId>,
}
impl DecorDelta {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.removed.is_empty()
            && self.lod_changed.is_empty()
            && self.loaded_villages.is_empty()
            && self.unloaded_villages.is_empty()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct WorldProfile {
    seed: u64,
    radius_bits: u64,
    layout: ForestLayoutSettings,
    terrain: ForestTerrainSettings,
    selected_recipe: Option<SelectedPlanetRecipe>,
}
impl WorldProfile {
    fn new(layout: &ForestLayout, terrain: &ForestTerrain) -> Option<Self> {
        layout.matches_terrain(terrain).then(|| Self {
            seed: layout.seed(),
            radius_bits: layout.radius_m().to_bits(),
            layout: layout.settings(),
            terrain: terrain.settings(),
            selected_recipe: terrain.selected_planet_recipe(),
        })
    }
}
/// Stable sparse local selection. Cached storage is bounded by caller caps and
/// four authored building plots per selected settlement, not planet size.
pub struct GlobalDecorStream {
    settings: DecorSettings,
    world: WorldProfile,
    last_direction: Option<DVec3>,
    last_peer_direction: Option<DVec3>,
    vegetation_cover_at_selection_m: [f64;2],
    all_cover_at_selection_m: [f64;2],
    residents: BTreeMap<DecorId, DecorResident>,
    villages: BTreeMap<VillageId, VillageBuildings>,
}
fn angle(a: DVec3, b: DVec3) -> f64 {
    a.cross(b).length().atan2(a.dot(b))
}
fn point_distance(a: DVec3, b: DVec3, r: f64) -> f64 {
    angle(a, b) * r
}
/// Exact closest distance to the finite minor great-circle arc, not midpoint.
fn road_distance(dir: DVec3, road: &RoadSegment, r: f64) -> f64 {
    let (a, b) = (road.start, road.end);
    let mut distance = point_distance(dir, a, r).min(point_distance(dir, b, r));
    if let Some(n) = a.cross(b).try_normalize() {
        if let Some(q) = (dir - n * dir.dot(n)).try_normalize() {
            // With short minor arcs, these oriented tests avoid acos seam
            // cancellation and never mistake the opposite hemisphere.
            if a.cross(q).dot(n) >= -1e-12 && q.cross(b).dot(n) >= -1e-12 {
                distance = distance.min(point_distance(dir, q, r));
            }
        }
    }
    (distance - road.half_width_m).max(0.)
}
fn ranked<T: Copy + Ord>(
    rows: impl Iterator<Item = (T, f64, bool)>,
    band: DecorBand,
) -> Vec<(T, f64)> { ranked_with_cover(rows, band).0 }
fn ranked_with_cover<T: Copy + Ord>(
    rows: impl Iterator<Item = (T, f64, bool)>,
    band: DecorBand,
) -> (Vec<(T, f64)>, f64) {
    let mut rows = rows
        .filter(|(_, d, old)| d.is_finite() && *d <= band.limit(*old))
        .collect::<Vec<_>>();
    let compare = |(a, d, old): &(T, f64, bool), (b, e, prior): &(T, f64, bool)| {
        band.rank(*d, *old)
            .total_cmp(&band.rank(*e, *prior))
            .then(a.cmp(b))
    };
    // The rank/ID ordering is total for unique source IDs. Only the admitted
    // prefix and the exact first omitted row matter; no need to sort all
    // eligible vegetation, roads or villages in a dense candidate disk.
    if rows.len() > band.max_resident {
        rows.select_nth_unstable_by(band.max_resident, compare);
    }
    let cover = rows.get(band.max_resident).map_or(band.enter_m, |(_, d, old)| {
        band.rank(*d, *old).clamp(0., band.enter_m)
    });
    rows.truncate(band.max_resident);
    rows.sort_unstable_by(compare);
    (rows.into_iter().map(|(id, d, _)| (id, d)).collect(), cover)
}
/// One bounded global cap. Reserve a symmetric nearest prefix for both
/// observers, deduplicate identical IDs, then fill leftover slots by the
/// original deterministic minimum-distance/hysteresis rank. Separate
/// complete cover witnesses use the first actual omitted distance for each
/// observer; a dense primary can no longer consume the other's entire cap.
fn ranked_for_views<T: Copy + Ord>(
    rows: impl Iterator<Item = (T, [f64; 2], bool)>,
    band: DecorBand,
    split: bool,
) -> (Vec<(T, f64)>, [f64; 2]) {
    if !split {
        let (ranked, cover) = ranked_with_cover(rows.map(|(id, d, old)| (id, d[0], old)), band);
        return (ranked, [cover, 0.]);
    }
    let mut rows = rows
        .filter(|(_, d, old)| {
            d.iter().all(|v| v.is_finite() && *v >= 0.) && d[0].min(d[1]) <= band.limit(*old)
        })
        .collect::<Vec<_>>();
    let rank = |d: f64, old: bool| band.rank(d, old);
    let mut selected = BTreeSet::new();
    let half = band.max_resident / 2;
    if half > 0 {
        for i in 0..2 {
            let mut own = rows
                .iter()
                .filter(|(_, d, old)| d[i] <= band.limit(*old))
                .collect::<Vec<_>>();
            // Membership alone matters here; selected IDs are ordered below.
            if own.len() > half {
                own.select_nth_unstable_by(half, |a, b| {
                    rank(a.1[i], a.2).total_cmp(&rank(b.1[i], b.2)).then(a.0.cmp(&b.0))
                });
            }
            selected.extend(own.into_iter().take(half).map(|row| row.0));
        }
    }
    let compare = |(a, d, old): &(T, [f64; 2], bool), (b, e, prior): &(T, [f64; 2], bool)| {
        rank(d[0].min(d[1]), *old)
            .total_cmp(&rank(e[0].min(e[1]), *prior))
            .then(a.cmp(b))
    };
    if selected.len() < band.max_resident {
        let prefix_len = rows.len().min(band.max_resident);
        if prefix_len < rows.len() {
            rows.select_nth_unstable_by(prefix_len, compare);
        }
        // Every global fill ID is within the first cap rows, because those
        // rows alone suffice to fill the cap even if all already selected IDs
        // are in that prefix. Input IDs are unique by the stable anchor maps.
        rows[..prefix_len].sort_unstable_by(compare);
        for (id, _, _) in &rows[..prefix_len] {
            if selected.len() == band.max_resident {
                break;
            }
            selected.insert(*id);
        }
    }
    let mut cover = [band.enter_m; 2];
    let mut out = Vec::with_capacity(selected.len());
    for row @ (id, d, _) in rows {
        if selected.contains(&id) {
            out.push(row);
        } else {
            for i in 0..2 {
                cover[i] = cover[i].min(d[i]);
            }
        }
    }
    out.sort_unstable_by(compare);
    (out.into_iter().map(|(id, d, _)| (id, d[0].min(d[1]))).collect(), cover)
}
impl GlobalDecorStream {
    pub fn new(
        layout: &ForestLayout,
        terrain: &ForestTerrain,
        settings: DecorSettings,
    ) -> Result<Self, String> {
        let world = WorldProfile::new(layout, terrain).ok_or("decor world profile mismatch")?;
        if !settings.validate(layout.radius_m()) {
            return Err("invalid decor streaming bands/caps".into());
        }
        Ok(Self {
            settings,
            world,
            last_direction: None,
            last_peer_direction: None,
            vegetation_cover_at_selection_m: [0.;2],
            all_cover_at_selection_m: [0.;2],
            residents: BTreeMap::new(),
            villages: BTreeMap::new(),
        })
    }
    pub fn residents(&self) -> impl Iterator<Item = &DecorResident> {
        self.residents.values()
    }
    pub fn resident(&self, id: DecorId) -> Option<&DecorResident> {
        self.residents.get(&id)
    }
    pub fn village(&self, id: VillageId) -> Option<&VillageBuildings> {
        self.villages.get(&id)
    }
    /// Optional V2 details share the existing selected village group and both
    /// accepted observers. No new residency band, roster selection or radius.
    /// Compound parts pass their common parent direction for coherent LOD.
    pub(crate) fn v2_detail_lod(&self,id:PlacementId,direction:DVec3,old:Option<DecorLod>)->Option<DecorLod>{
        if self.world.selected_recipe.is_none_or(|r|r.version()!=2)||id.seed!=self.world.seed||
            !(128..=137).contains(&id.slot)||!self.villages.contains_key(&id.village)||
            !direction.is_finite()||(direction.length_squared()-1.).abs()>1e-8{return None;}
        let radius=f64::from_bits(self.world.radius_bits);
        let mut d=point_distance(self.last_direction?,direction,radius);
        if let Some(peer)=self.last_peer_direction{d=d.min(point_distance(peer,direction,radius));}
        Some(self.settings.villages.lod(d,old))
    }
    pub fn last_direction(&self) -> Option<DVec3> {
        self.last_direction
    }
    pub(crate) fn last_peer_direction(&self) -> Option<DVec3> { self.last_peer_direction }
    /// Complete independently selected P2 vegetation/road/village prefix.
    /// Does not by itself establish visible roots, road publication or contact.
    pub(crate) fn split_cover_at_selection_m(&self) -> Option<f64> {
        self.last_peer_direction.map(|_|self.all_cover_at_selection_m[1])
    }
    /// Existing primary-only ranked selection. The same strict complete
    /// prefix is useful to certify a *nearby* second viewpoint when its
    /// whole requested region is still physically inside this one disk.
    pub(crate) fn primary_cover_at_selection_m(&self)->Option<f64>{
        self.last_direction.map(|_|self.all_cover_at_selection_m[0])
    }
    /// Complete selected vegetation prefix, not rendered/LOD0 readiness.
    pub fn vegetation_cover_at_selection_m(&self)->Option<f64>{
        self.last_direction.map(|_|self.vegetation_cover_at_selection_m[0])
    }
    pub(crate) fn peer_vegetation_cover_at_selection_m(&self)->Option<f64>{
        self.last_peer_direction.map(|_|self.vegetation_cover_at_selection_m[1])
    }
    pub fn update(
        &mut self,
        layout: &ForestLayout,
        terrain: &ForestTerrain,
        body_direction: DVec3,
    ) -> Result<DecorDelta, String> {
        self.update_observers(layout, terrain, body_direction, None)
    }
    /// One actual sparse world, max two independent observers. The explicit
    /// caller still must prove actual published charts/contacts before motion.
    /// Original global cap, stable IDs, nearest fair prefixes and min LOD.
    pub(crate) fn update_observers(
        &mut self, layout:&ForestLayout, terrain:&ForestTerrain,
        body_direction:DVec3, peer_direction:Option<DVec3>,
    )->Result<DecorDelta,String>{
        if WorldProfile::new(layout, terrain) != Some(self.world) {
            return Err("foreign decor profile".into());
        }
        let dir = body_direction
            .try_normalize()
            .filter(|d| d.is_finite())
            .ok_or("invalid decor observer direction")?;
        let r = layout.radius_m();
        let peer = peer_direction.map(|q|q.try_normalize().filter(|d|d.is_finite())
            .ok_or("invalid second decor observer direction")).transpose()?;
        let stable_peer=match (self.last_peer_direction,peer){
            (None,None)=>true,
            (Some(a),Some(b))=>point_distance(a,b,r)<=self.settings.refresh_distance_m+1e-8,
            _=>false,
        };
        if stable_peer && self.last_direction.is_some_and(|p|
            point_distance(p, dir, r) <= self.settings.refresh_distance_m + 1e-8)
        {
            return Ok(DecorDelta::default());
        }
        let point_ds=|q|[point_distance(dir,q,r),peer.map_or(0.,|p|point_distance(p,q,r))];
        let point_d=|q|{let d=point_ds(q);if peer.is_some(){d[0].min(d[1])}else{d[0]}};
        let road_ds=|road:&RoadSegment|[road_distance(dir,road,r),peer.map_or(0.,|p|road_distance(p,road,r))];
        let mut next = BTreeMap::<DecorId, DecorResident>::new();
        let mut delta = DecorDelta::default();
        let lod = |id, d, band: DecorBand| band.lod(d, self.residents.get(&id).map(|p| p.lod));
        // Existing E244 lazy cell culling and deterministic vegetation recipe.
        // Chart centered on actual observer (not the mutable render origin);
        // square conservatively encloses the exit geodesic disk.
        let w = r * (self.settings.vegetation.exit_m / r).tan() + 0.001;
        let mut plants=BTreeMap::new();
        // Both actual sparse query disks, never their broad bounding rectangle
        // and never a second renderer. Equal immutable IDs must agree.
        for center in std::iter::once(dir).chain(peer.filter(|q|q.distance_squared(dir)>1e-20)) {
            let anchors=project_residency_vegetation(layout,terrain,
                PatchBasis::new(center,r).ok_or("invalid observer basis")?,
                PatchBounds::symmetric(w).ok_or("invalid decor patch")?)?;
            for anchor in anchors {
                if plants.insert(anchor.id,anchor).is_some_and(|old|old!=anchor){
                    return Err("shared decor observer anchor differs".into());
                }
            }
        }
        let (ranked_plants,vegetation_cover)=ranked_for_views(
            plants.iter().map(|(&id, v)| {
                (
                    id,
                    point_ds(v.direction),
                    self.residents.contains_key(&DecorId::Vegetation(id)),
                )
            }),
            self.settings.vegetation,peer.is_some(),
        );
        for (id,d) in ranked_plants {
            let key = DecorId::Vegetation(id);
            next.insert(
                key,
                DecorResident {
                    anchor: DecorAnchor::Vegetation(plants[&id]),
                    lod: lod(key, d, self.settings.vegetation),
                },
            );
        }
        // Road anchor payload is full stable E244 segment, not a chart-clipped
        // polyline whose end geometry would churn as the camera moves.
        // The largest admissible distance is exit_m (retained rows). Query
        // both actual observer caps, union stable array indices, then apply
        // original exact distance, per-row enter/exit hysteresis and fair rank.
        // Rows outside both candidate caps cannot contribute to cover:
        // ranked_for_views already omits every row beyond its own band limit.
        let mut road_candidates = BTreeSet::new();
        let mut village_candidates = BTreeSet::new();
        for observer in std::iter::once(dir).chain(peer) {
            road_candidates.extend(layout.road_candidates(observer,self.settings.roads.exit_m/r));
            village_candidates.extend(layout.village_candidates(observer,self.settings.villages.exit_m/r));
        }
        let (road_ids,road_cover) = ranked_for_views(
            road_candidates.into_iter().map(|index| {
                let road = &layout.roads()[index];
                (
                    road.id,
                    road_ds(road),
                    self.residents.contains_key(&DecorId::Road(road.id)),
                )
            }),
            self.settings.roads,peer.is_some(),
        );
        for (id,d) in road_ids {
            // Frozen RoadId order supports a bounded identity lookup rather
            // than another global road scan just to publish selected payloads.
            let road = layout.road_by_id(id).ok_or("selected decor road missing")?;
            let key = DecorId::Road(id);
            next.insert(key, DecorResident {
                anchor: DecorAnchor::Road(*road),
                lod: lod(key,d,self.settings.roads),
            });
        }
        let (villages,village_cover) = ranked_for_views(
            village_candidates.into_iter().map(|index| {
                let v = &layout.villages()[index];
                (
                    v.id,
                    point_ds(v.direction).map(|d|(d-v.clearing_radius_m).max(0.)),
                    self.villages.contains_key(&v.id),
                )
            }),
            self.settings.villages,peer.is_some(),
        );
        let selected = villages
            .into_iter()
            .map(|(id, _)| id)
            .collect::<BTreeSet<_>>();
        let mut next_villages = BTreeMap::new();
        for id in selected {
            let v = if let Some(v) = self.villages.get(&id) {
                v.clone()
            } else {
                let v = place_village(layout, terrain, id)?;
                delta.loaded_villages.push(v.clone());
                v
            };
            for b in &v.buildings {
                let key = DecorId::Building(b.id);
                next.insert(
                    key,
                    DecorResident {
                        anchor: DecorAnchor::Building(b.clone()),
                        lod: lod(
                            key,
                            point_d(b.direction),
                            self.settings.villages,
                        ),
                    },
                );
            }
            next_villages.insert(id, v);
        }
        delta.unloaded_villages = self
            .villages
            .keys()
            .filter(|id| !next_villages.contains_key(id))
            .copied()
            .collect();
        for (&id, p) in &next {
            match self.residents.get(&id) {
                None => delta.added.push(p.clone()),
                Some(old) if old.anchor != p.anchor => {
                    return Err("stable decor anchor changed under immutable world profile".into());
                }
                Some(old) if old.lod != p.lod => delta.lod_changed.push(p.clone()),
                _ => {}
            }
        }
        delta.removed = self
            .residents
            .keys()
            .filter(|id| !next.contains_key(id))
            .copied()
            .collect();
        self.residents = next;
        self.villages = next_villages;
        self.vegetation_cover_at_selection_m=vegetation_cover;
        self.all_cover_at_selection_m=std::array::from_fn(|i|vegetation_cover[i].min(road_cover[i]).min(village_cover[i]));
        self.last_direction = Some(dir);
        self.last_peer_direction = peer;
        Ok(delta)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn settings() -> DecorSettings {
        let band = DecorBand {
            enter_m: 120.,
            exit_m: 140.,
            lod0_m: 30.,
            lod1_m: 70.,
            lod_hysteresis_m: 5.,
            max_resident: 100,
        };
        DecorSettings {
            vegetation: band,
            roads: DecorBand {
                max_resident: 12,
                ..band
            },
            villages: DecorBand {
                max_resident: 2,
                ..band
            },
            refresh_distance_m: 1.,
        }
    }
    #[test]
    fn v2_detail_lod_uses_only_existing_village_group_and_both_observers(){
        let settings=settings();
        let recipe=SelectedPlanetRecipe{size_id:1,version:2,face_resolution:262144,
            graph_face_side:56,village_count:24,additional_links:5,vegetation_subdivisions:8,
            biome_version:crate::terrain::biome::BIOME_RECIPE_VERSION};
        let village=VillageId(2);
        let id=PlacementId{seed:42,village,slot:128};
        let mut stream=GlobalDecorStream{
            settings,world:WorldProfile{seed:42,radius_bits:2000f64.to_bits(),layout:ForestLayoutSettings::default(),
                terrain:ForestTerrainSettings::default(),selected_recipe:Some(recipe)},
            last_direction:Some(DVec3::Y),last_peer_direction:None,vegetation_cover_at_selection_m:[0.;2],
            all_cover_at_selection_m:[0.;2],residents:BTreeMap::new(),villages:BTreeMap::new(),
        };
        let direction=DVec3::new(0.05,1.,0.).normalize();
        assert_eq!(stream.v2_detail_lod(id,direction,None),None);
        stream.villages.insert(village,VillageBuildings{seed:42,village,buildings:Vec::new(),homes:0,outbuilding:false});
        assert_eq!(stream.v2_detail_lod(id,direction,None),Some(DecorLod::Lod2));
        stream.last_peer_direction=Some(direction);
        assert_eq!(stream.v2_detail_lod(id,direction,Some(DecorLod::Lod2)),Some(DecorLod::Lod0));
        assert_eq!(stream.v2_detail_lod(PlacementId{slot:32,..id},direction,None),None);
        assert_eq!(stream.v2_detail_lod(PlacementId{seed:99,..id},direction,None),None);
        stream.world.selected_recipe=Some(SelectedPlanetRecipe{version:1,..recipe});
        assert_eq!(stream.v2_detail_lod(id,direction,None),None);
    }
    #[test]
    fn bounded_prefix_is_exactly_equivalent_to_full_sort_in_dense_disks() {
        // Keep a deliberately straightforward full-sort reference so changes
        // cannot silently change the fair cap, distance, tie or cover witness.
        fn reference(rows: &[(u32, [f64; 2], bool)], band: DecorBand, split: bool)
            -> (Vec<(u32, f64)>, [f64; 2]) {
            if !split {
                let mut v = rows.iter().copied().filter(|(_, d, old)| d[0].is_finite()
                    && d[0] <= band.limit(*old)).collect::<Vec<_>>();
                v.sort_by(|(a,d,old),(b,e,prior)| band.rank(d[0],*old)
                    .total_cmp(&band.rank(e[0],*prior)).then(a.cmp(b)));
                let cover = v.get(band.max_resident).map_or(band.enter_m, |(_,d,old)|
                    band.rank(d[0],*old).clamp(0.,band.enter_m));
                v.truncate(band.max_resident);
                return (v.into_iter().map(|(id,d,_)|(id,d[0])).collect(),[cover,0.]);
            }
            let mut v = rows.iter().copied().filter(|(_,d,old)|d.iter().all(|n|n.is_finite()&&*n>=0.)
                &&d[0].min(d[1])<=band.limit(*old)).collect::<Vec<_>>();
            let mut selected = BTreeSet::new();
            for i in 0..2 {
                let mut own = v.iter().filter(|(_, d, old)|d[i]<=band.limit(*old)).collect::<Vec<_>>();
                own.sort_by(|a,b|band.rank(a.1[i],a.2).total_cmp(&band.rank(b.1[i],b.2)).then(a.0.cmp(&b.0)));
                selected.extend(own.into_iter().take(band.max_resident/2).map(|row|row.0));
            }
            v.sort_by(|(a,d,old),(b,e,prior)|band.rank(d[0].min(d[1]),*old)
                .total_cmp(&band.rank(e[0].min(e[1]),*prior)).then(a.cmp(b)));
            for (id,_,_) in &v {
                if selected.len()==band.max_resident { break; }
                selected.insert(*id);
            }
            let mut cover = [band.enter_m;2];
            let mut out = Vec::new();
            for (id,d,_) in v {
                if selected.contains(&id) { out.push((id,d[0].min(d[1]))); }
                else { for i in 0..2 { cover[i]=cover[i].min(d[i]); } }
            }
            (out,cover)
        }
        let mut rows = (0..4096u32).map(|id| {
            let a = ((id*3571)%177) as f64;
            let b = ((id*2579)%193) as f64;
            (id, [a,b], id%3==0)
        }).collect::<Vec<_>>();
        rows.push((4096,[f64::NAN,0.],false));
        rows.push((4097,[0.,f64::INFINITY],true));
        rows.push((4098,[-1.,3.],false));
        rows.push((4099,[0.,0.],true));
        for &cap in &[1,2,3,7,100,500,4096,8192] {
            let band=DecorBand{max_resident:cap,..settings().vegetation};
            for split in [false,true] {
                let expected=reference(&rows,band,split);
                assert_eq!(ranked_for_views(rows.iter().copied(),band,split),expected);
                assert_eq!(ranked_for_views(rows.iter().rev().copied(),band,split),expected);
            }
        }
    }
    #[test]
    fn spatial_observer_union_preserves_full_scan_rank_hysteresis_and_coverage() {
        let terrain=ForestTerrain::new(42,2000.).unwrap();
        let layout=ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap();
        let r=terrain.radius_m();
        let home=layout.villages()[0].direction;
        for (a,b) in [(DVec3::Y,DVec3::NEG_Y),(home,-home),
            (DVec3::new(1.,1.,0.).normalize(),DVec3::new(1.,-1.,1.).normalize()),
            (home,home)] {
            let band=settings().roads;
            for split in [false,true] {
                let indices=std::iter::once(a).chain(split.then_some(b))
                    .flat_map(|q|layout.road_candidates(q,band.exit_m/r)).collect::<BTreeSet<_>>();
                let row=|i:usize| {
                    let v=&layout.roads()[i];
                    (v.id,[road_distance(a,v,r),if split {road_distance(b,v,r)} else {0.}],v.id.0%3==0)
                };
                assert_eq!(ranked_for_views(indices.into_iter().map(row),band,split),
                    ranked_for_views((0..layout.roads().len()).map(row),band,split));
                let band=settings().villages;
                let indices=std::iter::once(a).chain(split.then_some(b))
                    .flat_map(|q|layout.village_candidates(q,band.exit_m/r)).collect::<BTreeSet<_>>();
                let row=|i:usize| {
                    let v=&layout.villages()[i];
                    let d=|q| (point_distance(q,v.direction,r)-v.clearing_radius_m).max(0.);
                    (v.id,[d(a),if split {d(b)} else {0.}],v.id.0%3==0)
                };
                assert_eq!(ranked_for_views(indices.into_iter().map(row),band,split),
                    ranked_for_views((0..layout.villages().len()).map(row),band,split));
            }
        }
    }
    #[test]
    fn band_lod_hysteresis_cap_and_minor_arc() {
        let b = settings().vegetation;
        assert_eq!(b.lod(32., Some(DecorLod::Lod0)), DecorLod::Lod0);
        assert_eq!(b.lod(36., Some(DecorLod::Lod0)), DecorLod::Lod1);
        assert_eq!(b.lod(28., Some(DecorLod::Lod1)), DecorLod::Lod1);
        assert_eq!(b.lod(24., Some(DecorLod::Lod1)), DecorLod::Lod0);
        assert_eq!(b.lod(67., Some(DecorLod::Lod2)), DecorLod::Lod2);
        assert_eq!(b.lod(64., Some(DecorLod::Lod2)), DecorLod::Lod1);
        assert_eq!(
            ranked(
                [
                    (1, 121., true),
                    (2, 121., false),
                    (3, 141., true),
                    (4, 118., false)
                ]
                .into_iter(),
                DecorBand {
                    max_resident: 1,
                    ..b
                }
            ),
            vec![(1, 121.)]
        );
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        for road in layout.roads() {
            let mid = (road.start + road.end).normalize();
            assert!(road_distance(mid, road, 2000.) < 1e-8);
            assert!(road_distance(-mid, road, 2000.) > 1000.);
        }
    }
    #[test]
    fn independent_views_share_one_cap_fairly_and_have_exact_separate_omission_bounds(){
        let band=DecorBand{max_resident:4,..settings().vegetation};
        let rows=[(0,[1.,500.],false),(1,[2.,500.],false),(2,[3.,500.],false),
            (3,[4.,500.],false),(4,[500.,14.],false),(5,[500.,15.],false),(6,[500.,16.],false)];
        let (a,cover)=ranked_for_views(rows.into_iter(),band,true);
        assert_eq!(a,vec![(0,1.),(1,2.),(4,14.),(5,15.)]);assert_eq!(cover,[3.,16.]);
        let (b,inverse)=ranked_for_views(rows.into_iter().map(|(id,d,old)|(id,[d[1],d[0]],old)),band,true);
        assert_eq!(a,b);assert_eq!(inverse,[16.,3.]);
        let (both,_)=ranked_for_views([(1,[2.,3.],false),(2,[3.,2.],false),(3,[4.,4.],false)].into_iter(),band,true);
        assert_eq!(both.len(),3); // overlapping ID appears once
    }
    #[test]
    fn split_selection_uses_real_union_and_retains_shared_anchors() {
        let terrain=ForestTerrain::new(42,2000.).unwrap();
        let layout=ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap();
        let home=layout.villages().iter().find(|v|v.is_homebase).unwrap();
        let a=home.direction;
        let b=(a+home.access_heading*0.004).normalize();
        let mut split=GlobalDecorStream::new(&layout,&terrain,settings()).unwrap();
        split.update_observers(&layout,&terrain,a,Some(b)).unwrap();
        let initial=split.residents().map(|r|(r.id(),r.clone())).collect::<BTreeMap<_,_>>();
        assert!(split.last_peer_direction().is_some_and(|q|q.distance_squared(b)<1e-20));
        assert!(split.split_cover_at_selection_m().is_some());
        assert!(split.update_observers(&layout,&terrain,a,Some(b)).unwrap().is_empty());
        assert!(split.update_observers(&layout,&terrain,a,Some(DVec3::ZERO)).is_err());
        assert!(split.last_peer_direction().is_some_and(|q|q.distance_squared(b)<1e-20));
        let mut inverse=GlobalDecorStream::new(&layout,&terrain,settings()).unwrap();
        inverse.update_observers(&layout,&terrain,b,Some(a)).unwrap();
        assert_eq!(initial,inverse.residents().map(|r|(r.id(),r.clone())).collect::<BTreeMap<_,_>>());
        split.update_observers(&layout,&terrain,a,Some(-a)).unwrap();
        assert!(split.last_peer_direction().is_some_and(|q|q.distance_squared(-a)<1e-20));
        let far_counts=split.residents().fold([0usize;3],|mut n,r|{n[match r.id(){DecorId::Vegetation(_)=>0,DecorId::Road(_)=>1,DecorId::Building(_)=>2}]+=1;n});
        assert!(far_counts[0]<=settings().vegetation.max_resident&&far_counts[1]<=settings().roads.max_resident&&far_counts[2]<=settings().villages.max_resident*4);
        split.update(&layout,&terrain,a).unwrap();
        assert!(split.last_peer_direction().is_none());
        for row in split.residents(){
            if let Some(old)=initial.get(&row.id()){assert_eq!(row.anchor,old.anchor);}
        }
    }
    #[test]
    fn actual_seed_rebase_movement_revisit_preserves_stable_ids_and_caps() {
        let terrain = ForestTerrain::new(42, 2000.).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let mut stream = GlobalDecorStream::new(&layout, &terrain, settings()).unwrap();
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let dir = home.direction;
        let first = stream.update(&layout, &terrain, dir).unwrap();
        assert!(!first.added.is_empty());
        assert!(first.removed.is_empty());
        assert!(first.lod_changed.is_empty());
        assert!(
            first
                .loaded_villages
                .iter()
                .any(|v| v.village == home.id && v.homes == 3 && v.outbuilding)
        );
        let initial = stream
            .residents()
            .map(|p| (p.id(), p.clone()))
            .collect::<BTreeMap<_, _>>();
        let counts = |s: &GlobalDecorStream| {
            let mut a = [0; 3];
            for p in s.residents() {
                match p.id() {
                    DecorId::Vegetation(_) => a[0] += 1,
                    DecorId::Road(_) => a[1] += 1,
                    DecorId::Building(_) => a[2] += 1,
                }
            }
            assert!(a[0] <= 100 && a[1] <= 12 && a[2] <= 8);
            a
        };
        let a = counts(&stream);
        assert!(a[0] > 0 && a[1] > 0 && a[2] >= 4);
        // Same observer body point regardless of origin or radial scaling.
        assert!(
            stream
                .update(&layout, &terrain, dir * 2073.)
                .unwrap()
                .is_empty()
        );
        // 0.1m camera micro-movement falls below configured refresh-distance.
        let tangent = home.access_heading;
        assert!(
            stream
                .update(&layout, &terrain, (dir + tangent * 0.00005).normalize())
                .unwrap()
                .is_empty()
        );
        let mut updates = 0;
        let mut additions = 0;
        let mut removals = 0;
        for metres in [10., 20., 30., 50., 75., 110., 150.] {
            let d = (dir + tangent * (metres / 2000.)).normalize();
            let before = stream
                .residents()
                .map(|p| (p.id(), p.clone()))
                .collect::<BTreeMap<_, _>>();
            let delta = stream.update(&layout, &terrain, d).unwrap();
            let after = stream
                .residents()
                .map(|p| (p.id(), p.clone()))
                .collect::<BTreeMap<_, _>>();
            for id in before.keys().filter(|id| after.contains_key(id)) {
                assert_eq!(before[id].anchor, after[id].anchor);
            }
            assert_eq!(
                delta.removed.iter().copied().collect::<BTreeSet<_>>(),
                before
                    .keys()
                    .filter(|id| !after.contains_key(id))
                    .copied()
                    .collect()
            );
            assert_eq!(
                delta
                    .added
                    .iter()
                    .map(DecorResident::id)
                    .collect::<BTreeSet<_>>(),
                after
                    .keys()
                    .filter(|id| !before.contains_key(id))
                    .copied()
                    .collect()
            );
            assert_eq!(
                delta
                    .lod_changed
                    .iter()
                    .map(DecorResident::id)
                    .collect::<BTreeSet<_>>(),
                after
                    .keys()
                    .filter(|id| before.get(id).is_some_and(|p| p.lod != after[id].lod))
                    .copied()
                    .collect()
            );
            updates += delta.lod_changed.len();
            additions += delta.added.len();
            removals += delta.removed.len();
            counts(&stream);
        }
        assert!(updates > 0 && additions > 0 && removals > 0);
        stream.update(&layout, &terrain, -dir).unwrap();
        counts(&stream);
        assert!(stream.village(home.id).is_none());
        let revisit = stream.update(&layout, &terrain, dir).unwrap();
        assert_eq!(
            stream
                .residents()
                .map(|p| (p.id(), p.clone()))
                .collect::<BTreeMap<_, _>>(),
            initial
        );
        assert!(revisit.loaded_villages.iter().any(|v| v.village == home.id));
        // Actual cube seam: nearby positions on opposite faces retain all
        // common body anchors, never recreate the overlap on chart changes.
        let seam_a = DVec3::new(1., 0.9999, 0.2).normalize();
        let seam_b = DVec3::new(0.9999, 1., 0.2).normalize();
        stream.update(&layout, &terrain, seam_a).unwrap();
        let ids = stream
            .residents()
            .map(DecorResident::id)
            .collect::<BTreeSet<_>>();
        assert!(stream.update(&layout, &terrain, seam_b).unwrap().is_empty());
        assert_eq!(
            stream
                .residents()
                .map(DecorResident::id)
                .collect::<BTreeSet<_>>(),
            ids
        );
        println!(
            "DECOR_STREAM_OK first={a:?}, lod_updates={updates}, additions={additions}, removals={removals}, revisit=true"
        );
    }
}
