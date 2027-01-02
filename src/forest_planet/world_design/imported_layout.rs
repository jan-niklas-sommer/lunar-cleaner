//! Rehydrate a fully checked curated release layout. No graph/path search, terrain
//! sampling, vegetation or random placement. These indices are acceleration only.
use super::super::{CapEntry, ForestLayout, ForestLayoutSettings, ForestTerrain, RoadSegment,
    SpatialCapIndex, VillageAnchor, arc_angle};
use bevy::math::DVec3;
use std::collections::BTreeSet;
impl ForestLayout {
    pub(crate) fn from_cooked_geometry(terrain:&ForestTerrain, settings:ForestLayoutSettings,
        villages:Vec<VillageAnchor>, roads:Vec<RoadSegment>)->Result<Self,String>{
        let selected_recipe = terrain.selected_planet_recipe().ok_or("cooked unselected world")?;
        let radius=terrain.radius_m();
        settings.validate(radius).map_err(str::to_owned)?;
        if selected_recipe.graph_face_side!=settings.graph_face_side || selected_recipe.village_count!=settings.village_count
            || selected_recipe.additional_links!=settings.additional_links || selected_recipe.vegetation_subdivisions!=settings.vegetation_subdivisions
            || villages.len()!=usize::from(settings.village_count) || !villages.first().is_some_and(|v|v.is_homebase)
            || villages.iter().skip(1).any(|v|v.is_homebase) || roads.is_empty() || roads.windows(2).any(|r|r[0].id>=r[1].id){
            return Err("cooked layout differs from selected immutable recipe".into());
        }
            let road_caps: Vec<(DVec3, f64)> = roads
                .iter()
                .map(|r| ((r.start + r.end).normalize(), r.length_m / (2. * radius)))
                .collect();
            let road_index = SpatialCapIndex::new(roads.iter().zip(&road_caps).enumerate()
                .map(|(index, (road, &(center, half_arc)))| {
                    // In addition to canonical road_near, preserve decor and
                    // projection arc predicates. Grid edges are short minor arcs.
                    let angle = arc_angle(road.start, road.end);
                    ((1.0..=1_000_000.0).contains(&radius)
                        && (1e-5..=1.0).contains(&angle)
                        && (angle * 0.5 - half_arc).abs() <= 1e-10)
                        .then(|| CapEntry::new(index, center,
                            half_arc.max(angle * 0.5) + road.half_width_m / radius))
                        .flatten()
                }));
            let village_index = SpatialCapIndex::new(villages.iter().enumerate()
                .map(|(index, village)| (1.0..=1_000_000.0).contains(&radius)
                    .then(|| CapEntry::new(index, village.direction,
                        village.clearing_radius_m / radius)).flatten()));
        Ok(Self{seed:terrain.seed(),radius_m:radius,settings,terrain_profile:terrain.settings(),selected_recipe:Some(selected_recipe),
            villages,roads,road_caps,road_index,village_index,normal_homebase_excluded:BTreeSet::new()})
    }
}
