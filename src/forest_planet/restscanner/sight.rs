//! How to point at a thin cell tucked behind a higher edge. The raw point
//! is still the target. An alternative bearing must be an actual E245 first
//! hit on frost, close enough that the selected cell is within the existing
//! disc. No second area estimator, camera control, tool step or mask writes.
use super::survey::{Source, Target, arc_m};
use crate::{
    global_heat::standing_ground_reach,
    global_object_heat::{BodyHeatAim, HeatTarget, resolve_heat_target},
    preview_economy::{ForestTool, HeatPulse},
    preview_scene_contact::SceneContactQuery,
    terrain::ForestTerrain,
    thaw::{FULL_FROST, FrostCell, FrostSurface},
};
use bevy::{math::DVec3, prelude::World};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Advice {
    #[default]
    Bearing,
    Searching,
    Nearer,
    CheckAngle,
    /// The point is for the guide only. The original owner will resolve the
    /// actual player input again, including all intervening changes.
    Contact {
        point: DVec3,
        rim: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Key {
    cell: FrostCell,
    scalar: u8,
    origin: DVec3,
    height: f64,
    reach: f32,
    radius: f32,
    depth: f64,
}
#[derive(Default)]
pub struct Sight {
    key: Option<Key>,
    next: usize,
    last: Advice,
    age: u8,
}

pub struct Query<'a, 'w, 's> {
    pub world: &'a World,
    pub scene: &'a SceneContactQuery<'w, 's>,
    pub terrain: &'a ForestTerrain,
    pub surface: &'a FrostSurface,
    pub tool: &'a ForestTool,
    pub pulse: HeatPulse,
    pub aim: BodyHeatAim,
    pub depth_m: f64,
    pub max_pitch_rad: f64,
}

// Fixed number of read-only directions, not an expansion of tool reach.
// Try a sightline at the high lip first, then the actual cell and intermediate
// elevations. For an isolated dip also try nearby points inside the footprint.
const PROPOSALS: usize = 13;
const RECHECK: u8 = 8;
impl Sight {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// The caller reserves a single shared E245 ray. Never spend the ray
    /// twice in a frame, even when rechecking a moving blocker.
    pub fn step(
        &mut self,
        q: Query<'_, '_, '_>,
        t: Target,
        available: bool,
    ) -> Result<Advice, String> {
        let Source::Soil(p) = t.source else {
            self.clear();
            return Ok(Advice::Bearing);
        };
        let scalar = q.surface.frost_cell(p.cell).filter(|v| *v != 0);
        let Some(scalar) = scalar else {
            self.clear();
            return Ok(Advice::Bearing);
        };
        if !q.tool.supported
            || q.pulse.reach_m != q.tool.reach_m
            || !q.pulse.radius_m.is_finite()
            || q.pulse.radius_m <= 0.
            || !q.pulse.reach_m.is_finite()
            || q.pulse.reach_m <= 0.
            || !q.max_pitch_rad.is_finite()
            || !(0. ..=std::f64::consts::FRAC_PI_2).contains(&q.max_pitch_rad)
            || !q.depth_m.is_finite()
            || q.depth_m < 0.
            || !q.aim.origin.is_finite()
            || !q.aim.eye_height_m.is_finite()
            || q.aim.eye_height_m < 0.
            || q.terrain.radius_m().to_bits() != q.surface.radius_m().to_bits()
        {
            self.clear();
            return Err("invalid ground sight context".into());
        }
        let key = Key {
            cell: p.cell,
            scalar,
            origin: q.aim.origin,
            height: q.aim.eye_height_m,
            reach: q.pulse.reach_m,
            radius: q.pulse.radius_m,
            depth: q.depth_m,
        };
        if self.key != Some(key) {
            self.clear();
            self.key = Some(key);
            self.last = Advice::Searching;
        }
        let dir = q.surface.cell_direction(p.cell).ok_or("lost E243 target")?;
        let r = q.surface.radius_m();
        let base = q
            .terrain
            .ground_radius_m(dir)
            .ok_or("invalid terrain under pin")?;
        let low = base + q.depth_m * f64::from(scalar) / f64::from(FULL_FROST);
        let high = base + q.depth_m;
        let up = q.aim.origin.try_normalize().ok_or("invalid sight origin")?;
        let forward = (dir * high - q.aim.origin)
            .try_normalize()
            .ok_or("invalid ground bearing")?;
        let reach = standing_ground_reach(
            &q.tool.id,
            f64::from(key.reach),
            key.height,
            key.origin,
            forward,
        );
        let brush = f64::from(key.radius);
        if key.origin.distance(dir * high) > reach + brush {
            self.last = Advice::Nearer;
            return Ok(self.last);
        }
        if !available {
            return Ok(self.last);
        }
        if matches!(self.last, Advice::Contact { .. } | Advice::CheckAngle) && self.age < RECHECK {
            self.age += 1;
            return Ok(self.last);
        }
        self.age = 0;
        if self.next >= PROPOSALS {
            self.next = 0;
        }
        let candidate = self.next;
        let look = if candidate < 5 {
            let frac = [1., 0., 0.5, 0.75, 0.25][candidate];
            dir * (low + (high - low) * frac)
        } else {
            let front = (dir * up.dot(dir) - up)
                .try_normalize()
                .unwrap_or_else(|| dir.any_orthonormal_vector());
            let across = front.cross(dir);
            let d = [front, -front, across, -across][(candidate - 5) % 4];
            let angle = brush * 0.4 / r;
            let at = dir * angle.cos() + d * angle.sin();
            let floor = q.terrain.ground_radius_m(at).ok_or("invalid rim terrain")?;
            at * (floor + q.depth_m * if candidate < 9 { 1. } else { 0.5 })
        };
        let ray = (look - key.origin)
            .try_normalize()
            .ok_or("invalid guide ray")?;
        let pitch = ray.dot(up).clamp(-1., 1.).asin();
        if pitch.abs() <= q.max_pitch_rad {
            let aim = BodyHeatAim {
                forward: ray,
                ..q.aim
            };
            let hit = resolve_heat_target(
                q.world, q.scene, q.terrain, q.surface, q.tool, aim, q.depth_m,
            )
            .map_err(|e| format!("ground approach: {e:?}"))?;
            if let HeatTarget::Ground(g) = hit {
                // In the normalized cube chart, a cell's half-diagonal on
                // the sphere is bounded by the unprojected half-diagonal.
                // Keep the entire cell in the footprint with some aim slack.
                let bound = std::f64::consts::SQRT_2 * r / f64::from(q.surface.face_resolution());
                let gap = arc_m(g.direction, dir, r);
                if gap + bound <= brush && gap <= brush * 0.65 {
                    self.last = Advice::Contact {
                        point: g.point,
                        rim: q.surface.cell_at(g.direction) != Some(p.cell),
                    };
                    return Ok(self.last);
                }
            }
        }
        self.next += 1;
        self.last = if self.next >= PROPOSALS {
            Advice::CheckAngle
        } else {
            Advice::Searching
        };
        Ok(self.last)
    }
}

#[cfg(test)]
#[path = "sight_tests.rs"]
mod tests;
