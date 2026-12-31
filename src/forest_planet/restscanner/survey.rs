//! Presentation shortlist. The hierarchy is metric window → fixed sector →
//! connected spot in one mixed tile. A spot replaces its sector in a row;
//! parent and child are never added. Objects are separate, non-paying sites.
use super::{
    ground::GroundScan,
    objects::{ObjectPatch, ObjectScan},
    route::MAX_TARGETS,
};
use crate::{
    global_decor_stream::DecorId,
    global_map_adapter::MapPlayerPose,
    preview_economy::ForestEconomy,
    terrain::ForestTerrain,
    thaw::{FULL_FROST, FrostCell, FrostSurface, FrostTileKey},
};
use bevy::math::{DVec2, DVec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Key {
    Ground(FrostTileKey),
    Object(DecorId),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ToolRate {
    pub budget_m2: f64,
    pub step_s: f64,
}
impl ToolRate {
    pub fn from_owner(economy: &ForestEconomy) -> Option<Self> {
        let i = economy.selected_index();
        let (pulse, step_s) = economy
            .server_pulse_profile(i)
            .or_else(|| economy.server_configured_profile(i))?;
        Self::new(pulse.budget_m2, step_s)
    }
    pub fn new(budget_m2: f64, step_s: f64) -> Option<Self> {
        (budget_m2.is_finite() && budget_m2 > 0. && step_s.is_finite() && step_s > 0.)
            .then_some(Self { budget_m2, step_s })
    }
    /// A lower bound on tool cycles at perfect overlap efficiency. It is
    /// neither credited area nor a forecast of travel time or earnings.
    pub fn effort_s(self, work_m2: f64) -> Option<f64> {
        let nominal = (work_m2 / self.budget_m2).ceil() * self.step_s;
        (nominal > 0. && nominal.is_finite()).then_some(nominal)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub sector: FrostTileKey,
    pub cell: FrostCell,
    pub cells: u64,
    pub area_m2: f64,
    /// Hidden while the sector of a confirmed exact aim is being repaired.
    pub sector_m2: Option<f64>,
    pub detail: bool,
    /// Set only for a manually sighted positive E243 cell.
    pub exact: Option<u8>,
    pub worked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Source {
    Soil(Spot),
    Coating(ObjectPatch),
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub source: Source,
    pub dir: DVec3,
    pub distance_m: f64,
}
impl Target {
    pub fn key(self) -> Key {
        match self.source {
            Source::Soil(p) => Key::Ground(p.sector),
            Source::Coating(o) => Key::Object(o.site.id),
        }
    }
    /// Revalidate the actual cell, not a sector centroid or rendered alpha.
    pub fn body(
        self,
        surface: &FrostSurface,
        terrain: &ForestTerrain,
        depth_m: f64,
    ) -> Option<DVec3> {
        match self.source {
            Source::Coating(o) => Some(o.live_body_point),
            Source::Soil(p) => {
                let amount = surface.frost_cell(p.cell).filter(|v| *v != 0)?;
                let ground=terrain.frost_support_radius_m(self.dir)?;
                Some(self.dir * (ground + depth_m * f64::from(amount) / f64::from(FULL_FROST)))
            }
        }
    }
    fn priority(self) -> u8 {
        match self.source {
            Source::Soil(p) if p.detail => 0,
            Source::Coating(o) if o.coverage < 1. => 0,
            Source::Coating(_) => 1,
            Source::Soil(p) if p.worked => 2,
            Source::Soil(_) => 3,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Order {
    #[default]
    Remnants,
    Nearest,
    Objects,
}
impl Order {
    pub fn next(self) -> Self {
        match self {
            Self::Remnants => Self::Nearest,
            Self::Nearest => Self::Objects,
            Self::Objects => Self::Remnants,
        }
    }
    fn cmp(self, a: &Target, b: &Target) -> std::cmp::Ordering {
        use std::cmp::Ordering::Equal;
        let category = if self == Self::Nearest {
            Equal
        } else {
            a.priority().cmp(&b.priority())
        };
        // Compare quantities only within a common unit. Never compare a
        // coating thickness to square metres (that would break transitivity).
        category
            .then_with(|| match (a.source, b.source) {
                _ if self == Self::Nearest => Equal,
                (Source::Soil(x), Source::Soil(y)) if x.detail && y.detail => {
                    x.area_m2.total_cmp(&y.area_m2)
                }
                (Source::Coating(x), Source::Coating(y)) => x.coverage.total_cmp(&y.coverage),
                (Source::Coating(_), Source::Soil(_)) => std::cmp::Ordering::Less,
                (Source::Soil(_), Source::Coating(_)) => std::cmp::Ordering::Greater,
                _ => Equal,
            })
            .then_with(|| a.distance_m.total_cmp(&b.distance_m))
            .then_with(|| a.key().cmp(&b.key()))
    }
}

pub fn arc_m(a: DVec3, b: DVec3, radius_m: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * radius_m
}

/// Stable azimuthal equidistant chart, in metres. +x is right, -y is
/// forward, as on E265. This also works across cube edges and at the poles.
pub fn relative(pose: MapPlayerPose, target: DVec3, radius_m: f64) -> DVec2 {
    let right = pose.heading.cross(pose.direction);
    let tangent = DVec2::new(target.dot(right), -target.dot(pose.heading));
    let distance = arc_m(pose.direction, target, radius_m);
    tangent.try_normalize().unwrap_or_default() * distance
}
pub fn direction(pose: MapPlayerPose, xy_m: DVec2, radius_m: f64) -> DVec3 {
    let angle = xy_m.length() / radius_m;
    let u = xy_m.try_normalize().unwrap_or_default();
    let tangent = pose.heading.cross(pose.direction) * u.x - pose.heading * u.y;
    (pose.direction * angle.cos() + tangent * angle.sin()).normalize()
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    pub rows: Vec<Target>,
    pub sectors: usize,
    pub objects: usize,
    pub settled: bool,
    pub limited: bool,
}
impl List {
    /// At most MAX_TARGETS carried into the map or route. Scan summaries
    /// are reused until the dirty stamp, window or user selection changes.
    pub fn rank(
        scan: &GroundScan,
        surface: &FrostSurface,
        objects: &ObjectScan,
        pose: MapPlayerPose,
        order: Order,
    ) -> Self {
        let ground = Self::ground(scan, surface, pose, order);
        ground.combine(scan, surface, objects, pose, order, true)
    }

    /// The fixed shortlist is rebuilt only for actual changes to the cap.
    /// Rendering a new eye position or object contact reuses this part.
    pub fn ground(
        scan: &GroundScan,
        surface: &FrostSurface,
        pose: MapPlayerPose,
        order: Order,
    ) -> Self {
        let mut list = Self {
            settled: scan.complete(),
            limited: scan.limited(),
            ..Default::default()
        };
        let radius = surface.radius_m();
        let mut offer = |t: Target| {
            let at = list.rows.partition_point(|old| order.cmp(old, &t).is_le());
            if at < MAX_TARGETS {
                if list.rows.len() >= MAX_TARGETS {
                    list.rows.pop();
                }
                list.rows.insert(at, t);
            }
        };
        // One representative per coarse chart block for untouched snow.
        // Partial components retain full priority even when adjacent. This
        // avoids twelve nearly identical suggestions around the player's feet.
        // Nearest mode explicitly bypasses grouping of intact fields.
        let mut fields: [Option<Target>; 25] = [None; 25];
        let mut occupied = [false; 25];
        let center = scan.center();
        let basis = MapPlayerPose {
            direction: center,
            heading: center.any_orthonormal_vector(),
        };
        for sector in scan.patches() {
            list.sectors += 1;
            if order == Order::Objects {
                continue;
            }
            let nearest = order == Order::Nearest;
            let detail = if nearest {
                scan.details(sector.id).find(|d| d.cell == sector.nearest)
            } else {
                scan.details(sector.id).next()
            };
            let (cell, area_m2, cells) = detail.map(|d| (d.cell, d.area_m2, d.cells)).unwrap_or((
                if nearest { sector.nearest } else { sector.cell },
                sector.area_m2,
                sector.cells,
            ));
            let Some(dir) = surface.cell_direction(cell) else {
                continue;
            };
            let distance_m = arc_m(pose.direction, dir, radius);
            if surface.frost_cell(cell).is_none_or(|v| v == 0) {
                continue;
            }
            let target = Target {
                source: Source::Soil(Spot {
                    sector: sector.id,
                    cell,
                    cells,
                    area_m2,
                    sector_m2: Some(sector.area_m2),
                    detail: detail.is_some(),
                    exact: None,
                    worked: sector.partial,
                }),
                dir,
                distance_m,
            };
            if order == Order::Nearest {
                offer(target);
                continue;
            }
            let delta = relative(basis, dir, radius) * (2. / scan.radius_m());
            let bin = |d: f64| (d.round().clamp(-2., 2.) + 2.) as usize;
            let block = bin(delta.x) + 5 * bin(delta.y);
            if sector.partial || detail.is_some() {
                occupied[block] = true;
                offer(target);
            } else if fields[block].is_none_or(|old| order.cmp(&target, &old).is_lt()) {
                fields[block] = Some(target);
            }
        }
        for (blocked, row) in occupied.into_iter().zip(fields) {
            if !blocked && let Some(t) = row {
                offer(t);
            }
        }
        list
    }
    /// Read the immutable type from the existing E244 presentation. Reuse
    /// resolved names on re-ranking. At most one bounded resident pass when
    /// newly encountered IDs enter the shortlist. A missing type is optional.
    pub fn describe<'a>(
        &mut self,
        previous: &Self,
        residents: impl Iterator<Item = &'a crate::global_decor_stream::DecorResident>,
    ) {
        use crate::global_decor_stream::DecorAnchor;
        let mut wanted = Vec::new();
        for (i, target) in self.rows.iter_mut().enumerate() {
            let Source::Coating(o) = &mut target.source else {
                continue;
            };
            if !matches!(o.site.id, DecorId::Vegetation(_)) {
                continue;
            }
            if let Some(known) = previous.rows.iter().find_map(|prev| match prev.source {
                Source::Coating(prev) if prev.site.id == o.site.id => Some(prev.vegetation),
                _ => None,
            }) {
                o.vegetation = known;
            } else {
                wanted.push((o.site.id, i));
            }
        }
        if wanted.is_empty() {
            return;
        }
        for r in residents.take(super::chart::MAX_LOCAL_DECOR) {
            if let DecorAnchor::Vegetation(v) = &r.anchor
                && let Some(index) = wanted.iter().position(|(id, _)| *id == r.id())
            {
                let (_, i) = wanted.swap_remove(index);
                if let Source::Coating(o) = &mut self.rows[i].source {
                    o.vegetation = Some(v.kind);
                }
                if wanted.is_empty() {
                    break;
                }
            }
        }
    }

    /// An explicit user aim substitutes the sector representative, even
    /// if that sector fell outside the unpinned shortlist. Never add child
    /// work to a parent row or change the number of confirmed sectors.
    pub fn select_cell(
        &mut self,
        scan: &GroundScan,
        surface: &FrostSurface,
        pose: MapPlayerPose,
        cell: FrostCell,
        local: bool,
    ) -> Option<Key> {
        let (id, sector, detail, amount) = scan.confirmed_pin(surface, cell)?;
        let dir = surface.cell_direction(cell)?;
        let distance_m = arc_m(pose.direction, dir, surface.radius_m());
        if local && distance_m > scan.radius_m() + f64::EPSILON * surface.radius_m() {
            return None;
        }
        let target = Target {
            dir,
            distance_m,
            source: Source::Soil(Spot {
                sector: id,
                cell,
                cells: detail.cells,
                area_m2: detail.area_m2,
                sector_m2: sector.map(|s| s.area_m2),
                worked: sector.is_some_and(|s| s.partial),
                detail: true,
                exact: Some(amount),
            }),
        };
        let key = target.key();
        if let Some(item) = self.rows.iter_mut().find(|t| t.key() == key) {
            *item = target;
        } else {
            if self.rows.len() >= MAX_TARGETS {
                self.rows.pop();
            }
            self.rows.insert(0, target);
        }
        Some(key)
    }

    /// Distances always refer to the real player, including a remote pin.
    /// A remote chart never suggests a hand-tool object across the planet.
    pub fn combine(
        &self,
        scan: &GroundScan,
        surface: &FrostSurface,
        objects: &ObjectScan,
        pose: MapPlayerPose,
        order: Order,
        local: bool,
    ) -> Self {
        let radius = surface.radius_m();
        let mut list = self.clone();
        list.rows.retain_mut(|t| {
            t.distance_m = arc_m(pose.direction, t.dir, radius);
            let Source::Soil(p) = t.source else {
                return false;
            };
            (!local || t.distance_m <= scan.radius_m() + f64::EPSILON * radius)
                && surface.frost_cell(p.cell).is_some_and(|v| v > 0)
        });
        if local {
            for o in objects.patches() {
                let Some(dir) = o.live_body_point.try_normalize() else {
                    continue;
                };
                if o.distance_m > scan.radius_m()
                    || arc_m(pose.direction, dir, radius) > scan.radius_m()
                {
                    continue;
                }
                list.objects += 1;
                list.rows.push(Target {
                    source: Source::Coating(*o),
                    dir,
                    distance_m: o.distance_m,
                });
            }
        }
        list.rows.sort_unstable_by(|a, b| order.cmp(a, b));
        list.rows.truncate(MAX_TARGETS);
        list
    }
}
