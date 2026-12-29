//! Fixed, sparse sites beside the E244 road network. Prefer the actual
//! climate/relief of a settlement, then search its shoulders. No camera,
//! player, streaming state, wall clock or heat history enters this recipe.
use super::{Family, FindId, MuseumProfile, Site, profile::Spec};
use crate::{
    global_gas_sites::{GAS_SITE_RADIUS_M, GasCatalogue},
    layout::{ForestLayout, NodeId, VegetationKind, VillageAnchor},
    preview_global_layout::{LocalLayout, PatchBasis, PatchBounds, project_patch},
    preview_streaming_mesh::LocalFrame,
    preview_world_placements::place_village,
    preview_world_support::NormalHomebasePlan,
    terrain::{ForestTerrain, TerrainSample, WaterKind},
};
use bevy::math::DVec3;
use std::collections::{BTreeMap, BTreeSet};

fn arc(a: DVec3, b: DVec3, radius: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * radius
}

struct District {
    patch: LocalLayout,
    approaches: Vec<DVec3>,
}

struct Search<'a> {
    terrain: &'a ForestTerrain,
    layout: &'a ForestLayout,
    home: Option<&'a NormalHomebasePlan>,
    home_direction: DVec3,
    gas: GasCatalogue,
    districts: BTreeMap<NodeId, District>,
    sites: Vec<Site>,
    gap: f64,
}

impl Search<'_> {
    fn district(&mut self, village: VillageAnchor) -> Result<(), String> {
        if self.districts.contains_key(&village.node) {
            return Ok(());
        }
        let basis = PatchBasis::new(village.direction, self.layout.radius_m())
            .ok_or("invalid museum tangent frame")?;
        // Candidate centres must remain inside this patch minus the full
        // vegetation envelope. project_patch includes adjacent cube faces.
        let bounds = PatchBounds::symmetric(village.clearing_radius_m * 3. + self.gap)
            .ok_or("invalid museum district")?;
        let patch = project_patch(self.layout, self.terrain, basis, bounds)?;
        let houses = place_village(self.layout, self.terrain, village.id)?;
        let approaches = houses
            .buildings
            .into_iter()
            .flat_map(|b| b.entry_directions)
            .collect();
        self.districts
            .insert(village.node, District { patch, approaches });
        Ok(())
    }

    fn fit(&self, v: VillageAnchor, q: DVec3, spec: Spec, slot: u16) -> Option<Site> {
        let center = self.terrain.sample(q)?;
        let ground = center.ground_position();
        let incline = center.slope_radians();
        let radius = spec.footprint_radius_m;
        // Upper hull leans towards the slope, so reserve that projection too.
        let extent = radius + spec.model_height_m * incline.sin();
        let r = self.terrain.radius_m();
        let reference = extent * r / (center.ground_radius_m - extent);
        if center.water != WaterKind::Dry
            || incline.to_degrees() > spec.max_slope_deg
            || !self.layout.allows_vegetation(q, reference)
            || self
                .home
                .is_some_and(|home| home.blocks_unrelated(ground, extent))
            || self
                .gas
                .sites()
                .any(|g| arc(q, g.direction, r) < GAS_SITE_RADIUS_M + reference)
            || self
                .sites
                .iter()
                .any(|s| arc(q, s.direction, r) < s.reserved_m + reference + self.gap)
        {
            return None;
        }
        let district = self.districts.get(&v.node)?;
        // Same conservative art envelopes as E268 GasCatalogue::derive.
        let local = district.patch.basis.project(q)?.abs().max_element();
        if local + reference + 2. * 7.5 >= district.patch.bounds.max.x
            || district
                .approaches
                .iter()
                .any(|p| arc(*p, q, r) < reference + self.layout.settings().trail_half_width_m)
            || district.patch.vegetation.iter().any(|tree| {
                let broad = match tree.anchor.kind {
                    VegetationKind::Conifer | VegetationKind::Broadleaf | VegetationKind::Birch => {
                        7.5
                    }
                    VegetationKind::Deadwood => 2.8,
                    _ => 1.5,
                };
                arc(tree.anchor.direction, q, r) < reference + broad * tree.anchor.scale_hint
            })
        {
            return None;
        }

        // +Y is the actual sampled normal. The authored -Z faces the village.
        let up = center.normal;
        let x = v.direction.cross(up).try_normalize()?;
        let z = x.cross(up).try_normalize()?;
        let frame = LocalFrame::from_axes(ground, x, up, z).ok()?;
        // Test a disk rather than its centre only. Fixed sample count is a
        // numerical layout-quality parameter, never a thaw/reward threshold.
        for ring in [0.5, 1.] {
            for i in 0..16 {
                let a = std::f64::consts::TAU * f64::from(i) / 16.;
                let p = frame.local_to_body(DVec3::new(a.cos(), 0., a.sin()) * radius * ring);
                let edge = self.terrain.sample(p)?;
                if edge.water != WaterKind::Dry
                    || edge.slope_radians().to_degrees() > spec.max_slope_deg
                    || frame.body_to_local(edge.ground_position()).y.abs() > spec.bed_tolerance_m
                {
                    return None;
                }
            }
        }
        Some(Site {
            id: FindId {
                seed: self.terrain.seed(),
                village: v.node,
                family: spec.family,
                slot,
            },
            village: v.id,
            direction: q,
            frame,
            radius_m: radius,
            reserved_m: reference,
            height_m: spec.model_height_m,
            home_distance_m: arc(self.home_direction, q, r),
            home_district: v.is_homebase,
            elevation_m: center.elevation_m - self.terrain.settings().lake_level_m,
            moisture: center.moisture,
        })
    }

    fn candidate(&self, v: VillageAnchor, index: u32, spec: Spec) -> Option<DVec3> {
        let r = self.terrain.radius_m();
        let axis = v.access_heading;
        let cross = v.direction.cross(axis).try_normalize()?;
        let cfg = self.layout.settings();
        let width = cfg.road_half_width_m + cfg.trail_half_width_m + spec.footprint_radius_m;
        let d = v.clearing_radius_m + self.gap + spec.footprint_radius_m;
        let sign = if (index ^ v.node.0) & 1 == 0 { 1. } else { -1. };
        // First test both shoulders of the real first road. Then cover
        // concentric rings, in a low-discrepancy order around this village.
        let (along, side) = if index < 8 {
            (
                d + f64::from(index / 2) * cfg.route_sample_step_m,
                sign * width,
            )
        } else {
            let i = index - 8;
            let phase = f64::from(i) * std::f64::consts::PI * (3. - 5f64.sqrt());
            let dist = d + f64::from(i % 8) * cfg.route_sample_step_m;
            (phase.cos() * dist, phase.sin() * dist)
        };
        (v.direction * r + axis * along + cross * side).try_normalize()
    }
}

// A fixed distribution, not odds. Rarer families have fewer real instances.
// Negative scores rank high values first. Exact ties use the immutable node.
fn preference(family: Family, sample: TerrainSample, distance: f64) -> f64 {
    match family {
        Family::Fossil => -sample.moisture,
        Family::Dinosaur => sample.moisture,
        Family::GiantCreature => sample.elevation_m,
        Family::Treasure => distance,
        Family::Wreck => -sample.slope_radians(),
        Family::ResearchStation => -sample.elevation_m,
        Family::AlienTechnology => -distance,
    }
}

pub(super) fn generate(
    terrain: &ForestTerrain,
    layout: &ForestLayout,
    settings: &MuseumProfile,
    base: Option<&NormalHomebasePlan>,
) -> Result<Vec<Site>, String> {
    if !layout.matches_terrain(terrain)
        || terrain.radius_m() != settings.radius_m
        || base.is_some_and(|b| !b.matches(terrain, layout))
    {
        return Err("museum requires matching frozen terrain, layout and Homebase".into());
    }
    let home = layout
        .villages()
        .iter()
        .find(|v| v.is_homebase)
        .ok_or("missing home anchor")?;
    let mut search = Search {
        terrain,
        layout,
        home: base,
        home_direction: home.direction,
        gas: GasCatalogue::derive(terrain, layout)?,
        districts: BTreeMap::new(),
        sites: Vec::new(),
        gap: settings.gap_m,
    };
    for family in Family::ALL {
        let spec = settings.families[&family].spec;
        let mut order = Vec::new();
        for &v in layout.villages() {
            let sample = terrain
                .sample(v.direction)
                .ok_or("invalid settlement terrain")?;
            let score = preference(
                family,
                sample,
                arc(home.direction, v.direction, terrain.radius_m()),
            );
            order.push((v, score));
        }
        order.sort_by(|(a, x), (b, y)| x.total_cmp(y).then_with(|| a.node.cmp(&b.node)));
        let mut used = BTreeSet::new();
        let mut budget = settings.attempts;
        for slot in 0..spec.count {
            // The first spiral is always sought on the starting trail.
            let first = family == Family::Fossil && slot == 0;
            let mut candidates = order.clone();
            candidates.sort_by_key(|(v, _)| (first && !v.is_homebase, used.contains(&v.node)));
            let mut found = None;
            let mut pass = 0;
            'search: while budget > 0 {
                for &(v, _) in &candidates {
                    search.district(v)?;
                    for step in 0..16 {
                        if budget == 0 {
                            break 'search;
                        }
                        budget -= 1;
                        let q = search
                            .candidate(v, pass * 16 + step, spec)
                            .ok_or("invalid museum candidate")?;
                        if let Some(site) = search.fit(v, q, spec, slot) {
                            used.insert(v.node);
                            found = Some(site);
                            break 'search;
                        }
                    }
                }
                pass += 1;
            }
            search.sites.push(found.ok_or_else(|| format!(
                "expedition.discovery.{}[{slot}]: no dry, unobstructed site within attempts_per_family",
                family.key()
            ))?);
        }
    }
    Ok(search.sites)
}
