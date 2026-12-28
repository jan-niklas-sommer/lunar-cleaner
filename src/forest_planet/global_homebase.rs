//! Explicit opt-in globe showcase homebase; the approved authored local geometry
//! is reused, not replaced by a fictitious cabin or terrain modification.
use super::{BuildingFrame, DoorData, circle_rect as circle_rect64, door_blocks, earth_local};
use crate::{
    layout::{ForestLayout, VillageId},
    preview_world_placements::place_village,
    terrain::{ForestTerrain, WaterKind},
};
use bevy::math::{DVec2, DVec3};
use bevy::prelude::Vec2;
const BODY_RADIUS: f32 = 0.30;
fn circle_rect(p: Vec2, x0: f32, x1: f32, z0: f32, z1: f32, r: f32) -> bool {
    circle_rect64(
        p.as_dvec2(),
        x0 as f64,
        x1 as f64,
        z0 as f64,
        z1 as f64,
        r as f64,
    )
}
#[path = "preview_homebase.rs"]
mod authored;
pub const HOMEBASE_MODEL_PATH: &str = "forest/claude/infrastructure/base/models/homebase_lod0.glb";
#[derive(Clone, Debug, PartialEq)]
pub struct GlobalHomebase {
    pub frame: BuildingFrame,
    pub village: VillageId,
    pub seed: u64,
    profile: (u64, crate::terrain::ForestTerrainSettings),
}
impl GlobalHomebase {
    pub(super) fn matches(&self, t: &ForestTerrain) -> bool {
        self.seed == t.seed() && self.profile == (t.radius_m().to_bits(), t.settings())
    }
    /// A fixed-body plot search, explicitly separate from the existing home village
    /// and station. Entire authored envelope (including toe and overhang) is checked.
    pub fn place(layout: &ForestLayout, t: &ForestTerrain, start: DVec3) -> Result<Self, String> {
        if !layout.matches_terrain(t)
            || !start.is_finite()
            || (start.length_squared() - 1.).abs() > 1e-8
        {
            return Err("invalid showcase profile/spawn".into());
        }
        let home = layout
            .villages()
            .iter()
            .find(|v| v.is_homebase)
            .ok_or("missing home village")?;
        let village = place_village(layout, t, home.id)?;
        let r = t.radius_m();
        let axis = home.access_heading;
        let cross = home.direction.cross(axis).normalize();
        let dir_at = |d: f64, a: f64| {
            (home.direction * r + (axis * a.cos() + cross * a.sin()) * d).normalize()
        };
        let mut best: Option<(f64, Self)> = None;
        for d in (24..=100).step_by(4).map(f64::from) {
            for i in 0..32 {
                let a = i as f64 * std::f64::consts::TAU / 32.;
                let up = dir_at(d, a);
                let Some(sample) = t.sample(up) else { continue };
                if sample.water != WaterKind::Dry {
                    continue;
                }
                // Front faces the existing settlement, with alternate headings to follow slope.
                let toward = (home.direction - up * home.direction.dot(up)).normalize();
                for angle in [0., 0.4, -0.4, 0.8, -0.8, 1.2, -1.2] {
                    let angle: f64 = angle;
                    let back = -(toward * angle.cos() + up.cross(toward) * angle.sin());
                    let right = up.cross(back).normalize();
                    let mut frame = BuildingFrame {
                        origin: sample.ground_position(),
                        right,
                        up,
                        back,
                    };
                    let Some(toe) = earth_local(t, frame, 0., -17.) else {
                        continue;
                    };
                    frame.origin += up * (toe + 0.10);
                    // Broad rejects every existing cabin/entry corridor and station. Conservative circle around existing building plus body clearance.
                    let mut valid = true;
                    let mut min_y = f64::INFINITY;
                    let mut max_y = f64::NEG_INFINITY;
                    'grid: for x in [-7.8f64, -6., -4., -2., 0., 2., 4., 6., 7.8] {
                        for z in [
                            -17.6, -16., -14., -12., -10., -8., -6., -4., -2., 0., 2., 4., 6., 8.8,
                        ] {
                            if z < -8.8 && x.abs() > 2.6 {
                                continue;
                            }
                            let q = frame.to_body(DVec3::new(x, 0., z)).normalize();
                            if q.distance(start) * r < 4.
                                || layout.road_near(q, 1.25).is_some()
                                || village.buildings.iter().any(|b| {
                                    let extent =
                                        b.footprint.min.abs().max(b.footprint.max.abs()).length();
                                    q.distance(b.direction) * r < extent + 2.
                                        || b.entry_directions
                                            .iter()
                                            .any(|p| q.distance(*p) * r < 2.)
                                })
                                || t.sample(q).is_none_or(|s| s.water != WaterKind::Dry)
                            {
                                valid = false;
                                break 'grid;
                            }
                            let Some(y) = earth_local(t, frame, x, z) else {
                                valid = false;
                                break 'grid;
                            };
                            if z >= -8.8 {
                                min_y = min_y.min(y);
                                max_y = max_y.max(y);
                            }
                            if let Some(s) = authored::support(Vec2::new(x as f32, z as f32)) {
                                if y > s as f64 + 0.06 {
                                    valid = false;
                                    break 'grid;
                                }
                            }
                        }
                    }
                    if !valid || max_y - min_y > 2.2 || min_y < -1.5 || max_y > 1.5 {
                        continue;
                    }
                    // Toe and adjoining earth must meet without a hidden step.
                    if [-1.6, 0., 1.6].into_iter().any(|x| {
                        earth_local(t, frame, x, -17.).is_none_or(|y| (y + 0.10).abs() > 0.16)
                    }) {
                        continue;
                    }
                    let score = d + (max_y - min_y) * 5.;
                    let item = Self {
                        frame,
                        village: home.id,
                        seed: t.seed(),
                        profile: (r.to_bits(), t.settings()),
                    };
                    if best.as_ref().is_none_or(|(s, _)| score < *s) {
                        best = Some((score, item));
                    }
                }
            }
            if best.is_some() && d > best.as_ref().unwrap().0 {
                break;
            }
        }
        best.map(|(_, h)| h)
            .ok_or("no verified dry Homebase showcase plot; preserve existing village".into())
    }
    pub fn support_radius(&self, dir: DVec3) -> Option<f64> {
        let f = self.frame;
        let denom = dir.dot(f.up) - 0.29 * dir.dot(f.back);
        let ramp = (f.origin.dot(f.up) + 4.83 - 0.29 * f.origin.dot(f.back)) / denom;
        let mut result = None;
        if ramp.is_finite() && ramp > 0. && denom > 0. {
            let p = f.to_local(dir * ramp);
            if p.z >= -17. && p.z < -7. && p.x.abs() <= 1.995 {
                result = Some(ramp);
            }
        }
        if let Some((rad, p)) = f.ray_plane(dir, 2.8) {
            if p.y >= -7. && p.y <= 7.12 && p.x.abs() <= 6.12 {
                result = Some(result.map_or(rad, |old: f64| old.max(rad)));
            }
        }
        result
    }
    pub fn blocked(&self, foot: DVec3) -> bool {
        let p = self.frame.to_local(foot);
        if p.x.abs() > 8. || p.z < -18. || p.z > 9. {
            return false;
        }
        let at = Vec2::new(p.x as f32, p.z as f32);
        let support = authored::support(at).map(f64::from);
        // Preserve actual local walking envelope at the authored ramp and deck;
        // not an infinitely tall wall. Under-deck foundation stays solid.
        let walking = support.is_some_and(|s| p.y >= s - 0.25 && p.y < s + 2.45);
        let foundation = p.y < 2.8
            && p.y + 1.74 > -0.32
            && p.z >= -7.0
            && p.z <= 7.12
            && p.x.abs() <= 6.12
            && !walking;
        foundation
            || (walking && authored::blocked(at))
            || (p.y < 2.8 && support.is_none() && authored::blocked(at))
            || authored::DOORS
                .iter()
                .any(|d| door_blocks(d, DVec2::new(p.x, p.z), p.y))
    }
    pub fn contains_visual_envelope(&self, body: DVec3) -> bool {
        let p = self.frame.to_local(body);
        p.x.abs() <= 8. && p.z >= -18. && p.z <= 9.
    }
}


