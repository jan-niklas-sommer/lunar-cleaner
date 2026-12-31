//! E332-E336/E338 where life belongs. Deterministic from world seed, real
//! buildings, roads, water and slopes. No entity, no random clock: Host, Guest
//! and both split halves derive the very same places.
use super::{lifecycle::LifeId, roofs, wildlife::Species};
use crate::{
    layout::{ForestLayout, VillageAnchor, VillageId},
    preview_world_placements::PlacementId,
    terrain::{ForestTerrain, WaterKind},
};
use bevy::math::{DVec2, DVec3};
use std::f64::consts::TAU;
#[path = "../preview_building_data.rs"]
#[allow(dead_code)]
mod building_data;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub origin: DVec3,
    pub right: DVec3,
    pub up: DVec3,
    /// +Z of the model; it looks along -Z.
    pub back: DVec3,
}
impl Frame {
    pub fn looking(origin: DVec3, up: DVec3, toward: DVec3) -> Option<Self> {
        let up = up.try_normalize()?;
        let back = (up * toward.dot(up) - toward).try_normalize()?;
        Some(Self { origin, right: up.cross(back).try_normalize()?, up, back })
    }
    pub fn point(&self, p: DVec3) -> DVec3 {
        self.origin + self.right * p.x + self.up * p.y + self.back * p.z
    }
    /// Local pose on this frame, yaw about +Y.
    pub fn child(&self, at: DVec3, yaw: f64) -> Self {
        let (s, c) = yaw.sin_cos();
        Self {
            origin: self.point(at),
            right: self.right * c - self.back * s,
            up: self.up,
            back: self.right * s + self.back * c,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Role {
    /// Chopping block, woodpile and one woodcutter.
    Woodyard,
    /// Bench with two people sitting and one standing.
    Bench,
    /// Two to three people talking on the square.
    Talk { heads: u8 },
    Fire,
    Cook,
    RoofCat { spot: u8 },
    Dog,
    Bird { spot: u8 },
    ShoreAngler,
    BoatAngler,
    Wild(Species),
}
impl Role {
    pub fn is_wild(self) -> bool {
        matches!(self, Self::Wild(_))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub id: LifeId,
    pub role: Role,
    pub frame: Frame,
    pub village: Option<VillageId>,
    /// Ground or lake directions that must be free of frost.
    pub thaw: Vec<DVec3>,
    /// Building surface that must be free of frost, in model metres.
    pub roof: Option<(PlacementId, DVec3)>,
    /// Warm windows first: indoor life follows the village milestone.
    pub needs_warm_village: bool,
    /// Radius of the water surface an angler fishes in.
    pub water_m: Option<f64>,
}

/// The facts of one placed house, already lifted onto its foundation.
#[derive(Clone, Debug)]
pub struct Plot {
    pub id: PlacementId,
    pub model: &'static str,
    pub frame: Frame,
    pub min: DVec2,
    pub max: DVec2,
        pub entry: Vec<DVec3>,
}
impl Plot {
    fn has_kitchen(&self) -> bool {
        super::models::KUECHEN.iter().any(|k| k.0 == self.model)
    }
    /// Outline and worktop come from the same authored collider data as the
    /// walls the player bumps into.
    pub fn new(id: PlacementId, model: &'static str, frame: Frame, entry: Vec<DVec3>) -> Option<Self> {
        let data = building_data::CABIN_DATA.iter().find(|d| d.model == model)?;
        let (mut min, mut max) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
        for b in data.boxes {
            let b = b.bounds.map(f64::from);
            min = min.min(DVec2::new(b[0], b[4]));
            max = max.max(DVec2::new(b[1], b[5]));
        }
        min.is_finite().then_some(Self { id, model, frame, min, max, entry })
    }
    fn distance(&self, body: DVec3) -> f64 {
        let d = body - self.frame.origin;
        let p = DVec2::new(d.dot(self.frame.right), d.dot(self.frame.back));
        // Two metres in front of the door stay free.
        let min = self.min - DVec2::new(0., 1.6);
        (min - p).max(p - self.max).max(DVec2::ZERO).length()
    }
}

const STEEPEST: f64 = 0.14;

fn basis(up: DVec3) -> (DVec3, DVec3) {
    let x = up.cross(if up.y.abs() > 0.9 { DVec3::Z } else { DVec3::Y }).normalize();
    (x, up.cross(x))
}
fn ring(at: DVec3, r: f64, n: usize) -> impl Iterator<Item = DVec3> {
    let up = at.normalize();
    let (x, z) = basis(up);
    (0..n).map(move |i| {
        let (s, c) = (TAU * i as f64 / n as f64).sin_cos();
        (at + (x * c + z * s) * r).normalize()
    })
}
/// Center and two rings: the ground a scene really stands on.
const DISC_SAMPLES: usize = 17;
fn disc(at: DVec3, r: f64) -> Vec<DVec3> {
    std::iter::once(at.normalize()).chain(ring(at, r * 0.5, 6)).chain(ring(at, r, 10)).collect()
}

/// Each footprint has its own mandatory center and inner ring; in particular
/// melting the shore cannot compensate for frozen water under the float.
/// No samples are generated here and the predicate reads the existing frost.
pub fn ground_ready(samples: &[DVec3], clear: impl Fn(&DVec3) -> bool) -> bool {
    samples.len() % DISC_SAMPLES == 0
        && samples.chunks(DISC_SAMPLES).all(|ring| {
            // The first seven are mandatory. Once those pass, only the ten
            // rim cells remain: at most one may be frozen (16/17 == 94%).
            // Do not query the same canonical frost cells twice; also stop
            // once a second frozen rim cell makes the footprint impossible.
            ring[..7].iter().all(&clear)
                && ring[7..].iter().filter(|d| !clear(d)).take(2).count() < 2
        })
}

/// Direction of equal height that comes closest to `wish`.
fn along_contour(terrain: &ForestTerrain, at: DVec3, wish: DVec3) -> DVec3 {
    let (x, z) = basis(at.normalize());
    let high = |d: DVec3| terrain.ground_radius_m((at + d * 1.2).normalize()).unwrap_or(at.length());
    let rise = x * (high(x) - high(-x)) + z * (high(z) - high(-z));
    if rise.length() < 0.02 {
        return wish;
    }
    let level = at.normalize().cross(rise);
    if level.dot(wish) < 0. { -level } else { level }
}

struct Taken(Vec<(DVec3, f64)>);

struct Survey<'a> {
    terrain: &'a ForestTerrain,
    layout: &'a ForestLayout,
    plots: &'a [Plot],
    village: &'a VillageAnchor,
}
impl Survey<'_> {
    fn free(&self, at: DVec3, r: f64, taken: &Taken) -> bool {
        self.plots.iter().all(|p| {
            p.distance(at) >= r + 0.5 && p.entry.iter().all(|e| (*e * at.length()).distance(at) >= r + 0.9)
        }) && taken.0.iter().all(|(o, q)| o.distance(at) >= r + q + 0.9)
            && self.layout.road_near(at.normalize(), r + 0.5).is_none()
            && std::iter::once(at.normalize()).chain(ring(at, r, 8)).all(|d| {
                self.terrain.sample(d).is_some_and(|s| {
                    s.water == WaterKind::Dry
                        && s.slope_radians() <= STEEPEST
                        && (s.ground_radius_m - at.length()).abs() < 0.10 + r * STEEPEST
                })
            })
    }
    /// Best free spot around `near`. Ties are broken by the stable id.
    fn find(&self, id: LifeId, near: DVec3, from: f64, to: f64, r: f64, taken: &Taken) -> Option<DVec3> {
        let up = near.normalize();
        let (x, z) = basis(up);
        let turn = id.unit(1) * TAU;
        let mut distance = from;
        while distance <= to {
            let n = ((distance * TAU / 1.6) as usize).max(6);
            for i in 0..n {
                let (s, c) = (turn + TAU * i as f64 / n as f64).sin_cos();
                let dir = (near + (x * c + z * s) * distance).normalize();
                if let Some(at) = self.terrain.ground_position(dir) {
                    if at.distance(self.village.ground_position) <= self.village.clearing_radius_m + 9.
                        && self.free(at, r, taken)
                    {
                        return Some(at);
                    }
                }
            }
            distance += 1.2;
        }
        None
    }
}

/// All possible scenes of one village, always in the same order.
pub fn village(layout: &ForestLayout, terrain: &ForestTerrain, village: &VillageAnchor, plots: &[Plot]) -> Vec<Place> {
    let mut out = Vec::new();
    if plots.len() < 2 {
        return out;
    }
    let survey = Survey { terrain, layout, plots, village };
    let mut taken = Taken(Vec::new());
    let id = |slot| LifeId { seed: layout.seed(), place: u64::from(village.id.0), slot };
    let heart = plots.iter().map(|p| p.frame.origin).sum::<DVec3>().normalize();
    let heart = terrain.ground_position(heart).unwrap_or(village.ground_position);
    let homes = || plots.iter().filter(|p| p.has_kitchen());
    let mut stand = |slot: u16, role: Role, near: DVec3, from: f64, to: f64, r: f64, look: Option<DVec3>| {
        let id = id(slot);
        let at = survey.find(id, near, from, to, r, &taken)?;
        taken.0.push((at, r));
        let toward = look.map(|l| l - at).unwrap_or_else(|| ring(at, 1., 16).nth((id.hash(2) % 16) as usize).unwrap() * at.length() - at);
        // Block and woodcutter work across the slope: both stand level.
        let toward = if role == Role::Woodyard { along_contour(terrain, at, toward) } else { toward };
        out.push(Place {
            id, role, frame: Frame::looking(at, at.normalize(), toward)?, village: Some(village.id),
            thaw: disc(at, r), roof: None, needs_warm_village: false, water_m: None,
        });
        Some(at)
    };
    let fire = stand(0, Role::Fire, heart, 0., 16., 2.4, None);
    let square = fire.unwrap_or(heart);
    stand(1, Role::Bench, square, 3.5, 18., 1.7, Some(square));
    let yard = plots.iter().find(|p| !p.has_kitchen()).map_or(heart, |p| p.frame.origin);
    stand(2, Role::Woodyard, yard, 4., 18., 2.1, Some(square));
    stand(3, Role::Talk { heads: 2 + (id(3).hash(5) % 2) as u8 }, square, 5., 20., 1.3, Some(square));
    if let Some(p) = homes().next() {
        let door = p.frame.point(DVec3::new(p.max.x + 0.6, 0., p.min.y));
        stand(4, Role::Dog, door, 0.8, 9., 0.8, Some(square));
    }
    let house = |slot: u16, role, p: &Plot, frame, spot: DVec3, warm| Place {
        id: id(slot), role, frame, village: Some(village.id),
        thaw: Vec::new(), roof: Some((p.id, spot)), needs_warm_village: warm, water_m: None,
    };
    if let Some(p) = homes().max_by_key(|p| id(u16::from(p.id.slot)).hash(6)) {
        if let Some((at, yaw)) = super::models::KUECHEN.iter().find(|k| k.0 == p.model).map(|k| (k.1, k.2)) {
            let mut cook = house(5, Role::Cook, p, p.frame.child(at, yaw), at, true);
            cook.roof = None;
            // The way to the door has to be open, not only the room.
            cook.thaw = disc(p.frame.point(DVec3::new(0., 0., p.min.y - 0.6)), 0.8);
            out.push(cook);
        }
    }
    let mut slot = 8;
    for p in plots {
        for (n, (_, s)) in roofs::CAT_SPOTS.iter().filter(|(m, _)| *m == p.model).enumerate() {
            slot += 1;
            // Not every roof every day, but always the same roofs.
            if id(slot).unit(7) > 0.6 {
                continue;
            }
            let at = DVec3::new(s[0], s[1], s[2]);
            let normal = p.frame.right * s[3] + p.frame.up * s[4] + p.frame.back * s[5];
            // Lies along the slope line, so that no paw hangs downhill.
            let level = normal.cross(p.frame.up);
            let level = level.try_normalize().unwrap_or(p.frame.right);
            let level = if id(slot).hash(8) & 1 == 0 { level } else { -level };
            if let Some(frame) = Frame::looking(p.frame.point(at), normal, level) {
                out.push(house(slot, Role::RoofCat { spot: n as u8 }, p, frame, at, false));
            }
        }
    }
    let mut slot = 24;
    for p in plots {
        for (n, (_, s)) in roofs::BIRD_SPOTS.iter().filter(|(m, _)| *m == p.model).enumerate() {
            slot += 1;
            let at = DVec3::from_array(*s);
            let look = p.frame.right * (TAU * id(slot).unit(9)).cos() + p.frame.back * (TAU * id(slot).unit(9)).sin();
            if let Some(frame) = Frame::looking(p.frame.point(at), p.frame.up, look) {
                out.push(house(slot, Role::Bird { spot: n as u8 }, p, frame, at, false));
            }
        }
    }
    out.extend(shore(layout, terrain, village, plots, &taken));
    out
}

/// Nearest honest lake shore within a short walk, if this village has one.
fn shore(layout: &ForestLayout, terrain: &ForestTerrain, village: &VillageAnchor, plots: &[Plot], taken: &Taken) -> Vec<Place> {
    const REACH: f64 = 220.;
    const STEP: f64 = 2.;
    let base = village.ground_position;
    let up = village.direction;
    let (x, z) = basis(up);
    let id = |slot| LifeId { seed: layout.seed(), place: u64::from(village.id.0), slot };
    let lake = |d: DVec3| terrain.sample(d).filter(|s| s.water == WaterKind::Lake);
    let mut best: Option<(f64, DVec3, DVec3, f64)> = None;
    for i in 0..40 {
        let (s, c) = (TAU * i as f64 / 40.).sin_cos();
        let out = x * c + z * s;
        let at = |m: f64| (base + out * m).normalize();
        let mut m = 8.;
        while m < best.map_or(REACH, |b| b.0) {
            if lake(at(m)).is_none() {
                m += STEP;
                continue;
            }
            // Bisect the water line, then stand half a metre behind it.
            let (mut dry, mut wet) = (m - STEP, m);
            for _ in 0..8 {
                let mid = (dry + wet) * 0.5;
                if lake(at(mid)).is_some() { wet = mid } else { dry = mid }
            }
            let stand = at(dry - 0.55);
            let ok = terrain.sample(stand).is_some_and(|g| {
                g.water == WaterKind::Dry && g.slope_radians() < 0.32
            }) && [2., 4., 6.].iter().all(|k| lake(at(wet + k)).is_some());
            let level = lake(at(wet + 3.)).and_then(|s| s.water_surface_radius_m);
            if let (true, Some(level)) = (ok, level) {
                let foot = terrain.ground_position(stand).unwrap();
                let height = foot.length() - level;
                if (-0.02..0.7).contains(&height)
                    && layout.road_near(stand, 0.8).is_none()
                    && plots.iter().all(|p| p.distance(foot) > 1.6)
                    && taken.0.iter().all(|(o, r)| o.distance(foot) > r + 1.5)
                {
                    best = Some((m, foot, at(wet + 5.) * level, level));
                }
            }
            break;
        }
    }
    let Some((_, foot, water, level)) = best else { return Vec::new() };
    let mut out = Vec::new();
    let toward = water - foot;
    if let Some(frame) = Frame::looking(foot, foot.normalize(), toward) {
        let float = foot + toward.normalize() * 4.;
        let mut thaw = disc(foot, 0.9);
        thaw.extend(disc(float, 1.));
        out.push(Place {
            id: id(40), role: Role::ShoreAngler, frame, village: Some(village.id),
            thaw, roof: None, needs_warm_village: false, water_m: Some(level),
        });
    }
    // Enough water under the keel and all around the slowly drifting boat.
    let ahead = Frame::looking(foot, foot.normalize(), toward);
    if let Some(ahead) = ahead {
        let spot = (0..45).find_map(|i| {
            let (far, side) = (9. + (i / 5) as f64 * 1.7, [0., 5., -5., 9., -9.][i % 5]);
            let dir = ahead.point(DVec3::new(side, 0., -far)).normalize();
            let deep = |d: DVec3| lake(d).is_some_and(|s| s.water_surface_radius_m.is_some_and(|w| w - s.ground_radius_m > 0.45 && (w - level).abs() < 0.02));
            (deep(dir) && ring(dir * level, 3.4, 12).all(deep)).then_some(dir)
        });
        if let Some(dir) = spot {
            let look = ring(dir * level, 1., 16).nth((id(41).hash(3) % 16) as usize).unwrap() * level - dir * level;
            if let Some(frame) = Frame::looking(dir * level, dir, look) {
                out.push(Place {
                    id: id(41), role: Role::BoatAngler, frame, village: Some(village.id),
                    thaw: disc(dir * level, 3.4), roof: None, needs_warm_village: false, water_m: Some(level),
                });
            }
        }
    }
    out
}

const WILD_CELL_M: f64 = 62.;

/// Sparse woodland habitats within reach. A fixed grid on the cube faces
/// gives every spot one permanent identity without a planet wide scan.
pub fn habitats(layout: &ForestLayout, terrain: &ForestTerrain, observer: DVec3, reach_m: f64) -> Vec<Place> {
    let Some(up) = observer.try_normalize() else { return Vec::new() };
    let radius = terrain.radius_m();
    let cells = ((TAU / 4. * radius / WILD_CELL_M).round() as i64).max(1);
    let (x, z) = basis(up);
    let mut keys = std::collections::BTreeSet::new();
    let n = (reach_m / (WILD_CELL_M * 0.45)).ceil() as i32;
    for a in -n..=n {
        for b in -n..=n {
            let p = up * radius + (x * f64::from(a) + z * f64::from(b)) * WILD_CELL_M * 0.45;
            keys.insert(cell(p.normalize(), cells));
        }
    }
    keys.into_iter().filter_map(|(face, u, v)| {
        let key = face as u64 * (cells * cells) as u64 + (u * cells + v) as u64;
        let id = LifeId { seed: layout.seed(), place: 1 << 40 | key, slot: 0 };
        if id.unit(20) > 0.55 {
            return None;
        }
        (0..6u64).find_map(|i| {
            let f = |k: i64, salt: u64| (k as f64 + 0.15 + 0.7 * id.unit(salt + i * 2)) / cells as f64 * 2. - 1.;
            let dir = face_direction(face, f(u, 21), f(v, 22));
            let s = terrain.sample(dir)?;
            let at = s.ground_position();
            let calm = s.water == WaterKind::Dry && s.slope_radians() < 0.30
                && layout.road_near(dir, 7.).is_none()
                && layout.villages().iter().all(|w| w.ground_position.distance(at) > w.clearing_radius_m + 22.)
                && ring(at, 3., 8).all(|d| terrain.sample(d).is_some_and(|s| s.water == WaterKind::Dry));
            if !calm {
                return None;
            }
            let open = s.moisture; // Reuse the exact sample above, not a second terrain query.
            let species = match id.unit(40) + 0.25 * (open - 0.5) {
                k if k < 0.36 => Species::Hare,
                k if k < 0.66 => Species::Fox,
                _ => Species::Deer,
            };
            let look = ring(at, 1., 16).nth((id.hash(41) % 16) as usize)? * at.length() - at;
            Some(Place {
                id, role: Role::Wild(species), frame: Frame::looking(at, dir, look)?, village: None,
                // It also needs open ground to run, not a hole in the snow.
                thaw: disc(at, 6.), roof: None, needs_warm_village: false, water_m: None,
            })
        })
        // Only after the home is settled: the player's position may decide
        // whether it is near, never where it is.
        .filter(|place| place.frame.origin.distance(observer) <= reach_m)
    }).collect()
}
fn cell(d: DVec3, cells: i64) -> (u8, i64, i64) {
    let a = d.abs();
    let (face, u, v, m) = if a.x >= a.y && a.x >= a.z {
        (if d.x > 0. { 0 } else { 1 }, d.y, d.z, a.x)
    } else if a.y >= a.z {
        (if d.y > 0. { 2 } else { 3 }, d.x, d.z, a.y)
    } else {
        (if d.z > 0. { 4 } else { 5 }, d.x, d.y, a.z)
    };
    let k = |t: f64| (((t / m + 1.) * 0.5 * cells as f64) as i64).clamp(0, cells - 1);
    (face, k(u), k(v))
}
fn face_direction(face: u8, u: f64, v: f64) -> DVec3 {
    match face {
        0 => DVec3::new(1., u, v),
        1 => DVec3::new(-1., u, v),
        2 => DVec3::new(u, 1., v),
        3 => DVec3::new(u, -1., v),
        4 => DVec3::new(u, v, 1.),
        _ => DVec3::new(u, v, -1.),
    }
    .normalize()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ground_ready_reads_each_canonical_cell_only_once() {
        let all: Vec<_> = (0..DISC_SAMPLES).map(|i| DVec3::splat(i as f64)).collect();
        let calls = std::cell::Cell::new(0);
        let clear = |_: &DVec3| { calls.set(calls.get() + 1); true };
        assert!(ground_ready(&all, clear));
        assert_eq!(calls.get(), 17, "old path performed 24 reads on every clear disc");
        calls.set(0);
        assert!(!ground_ready(&all, |d| { calls.set(calls.get() + 1); d.x != 7. && d.x != 8. }));
        assert_eq!(calls.get(), 9);
        for mask in 0..(1usize << DISC_SAMPLES) {
            let clear = |d: &DVec3| mask & (1usize << d.x as usize) != 0;
            let expected = all.iter().take(7).all(&clear) && all.iter().filter(|d| clear(d)).count() * 10 >= all.len() * 9;
            assert_eq!(ground_ready(&all, clear), expected);
        }
    }
    #[test]
    fn shore_and_float_need_their_own_clear_footprints() {
        let mut both = disc(DVec3::Y * 1000., 1.);
        both.extend(disc(DVec3::new(4., 1000., 0.), 1.));
        let frozen_float = both[DISC_SAMPLES];
        assert!(!ground_ready(&both, |d| *d != frozen_float));
        let rim = both[DISC_SAMPLES - 1];
        assert!(ground_ready(&both, |d| *d != rim));
        assert!(ground_ready(&both, |_| true));
        assert!(!ground_ready(&both[..both.len()-1], |_| true));
    }

    use super::building_data::CABIN_DATA;
    use crate::{layout::ForestLayoutSettings, preview_world_placements::place_village};
    fn plots(layout: &ForestLayout, terrain: &ForestTerrain, id: VillageId) -> Vec<Plot> {
        let placed = place_village(layout, terrain, id).unwrap();
        placed.buildings.iter().map(|b| {
            let frame = Frame::looking(b.ground_position, b.direction, b.front_heading).unwrap();
            Plot::new(b.id, b.model, frame, b.entry_directions.clone()).unwrap()
        }).collect()
    }
    fn world(seed: u64, radius: f64) -> (ForestTerrain, ForestLayout) {
        let t = ForestTerrain::new(seed, radius).unwrap();
        let l = ForestLayout::new(&t, ForestLayoutSettings::default()).unwrap();
        (t, l)
    }
    fn check(seed: u64, radius: f64) {
        let (t, l) = world(seed, radius);
        let mut count = std::collections::BTreeMap::new();
        for v in l.villages().iter().take(8) {
            let p = plots(&l, &t, v.id);
            let all = village(&l, &t, v, &p);
            assert_eq!(all, village(&l, &t, v, &p), "not deterministic");
            let ids: std::collections::BTreeSet<_> = all.iter().map(|x| x.id).collect();
            assert_eq!(ids.len(), all.len(), "duplicate identity");
            for a in &all {
                *count.entry(format!("{:?}", a.role).split([' ', '{']).next().unwrap().to_owned()).or_insert(0) += 1;
                let f = a.frame;
                assert!((f.right.cross(f.up) - f.back).length() < 1e-9 && f.origin.is_finite());
                assert!(!a.thaw.is_empty() || a.roof.is_some());
                match a.role {
                    Role::Fire | Role::Bench | Role::Woodyard | Role::Talk { .. } | Role::Dog => {
                        assert!(l.road_near(f.origin.normalize(), 0.4).is_none(), "on the road");
                        assert!(p.iter().all(|b| b.distance(f.origin) > 1.));
                        assert_eq!(t.sample(f.origin).unwrap().water, WaterKind::Dry);
                    }
                    Role::ShoreAngler => {
                        assert_eq!(t.sample(f.origin).unwrap().water, WaterKind::Dry);
                        assert_eq!(t.sample(f.point(DVec3::NEG_Z * 4.)).unwrap().water, WaterKind::Lake);
                    }
                    Role::BoatAngler => for d in ring(f.origin, 3., 16) {
                        let s = t.sample(d).unwrap();
                        assert!(s.water_surface_radius_m.unwrap() - s.ground_radius_m > 0.3, "keel on ground");
                    },
                    _ => {}
                }
            }
        }
        for role in ["Fire", "Bench", "Woodyard", "Talk", "Cook", "RoofCat", "Dog", "Bird", "ShoreAngler", "BoatAngler"] {
            assert!(count.get(role).is_some_and(|n| *n > 0), "nobody plays {role}: {count:?}");
        }
        println!("seed {seed} r {radius}: {} villages {count:?}", l.villages().len());
        for v in l.villages().iter().take(4) {
            let at = (v.ground_position + basis(v.direction).0 * 90.).normalize() * radius;
            let wild = habitats(&l, &t, at, 90.);
            assert_eq!(wild, habitats(&l, &t, at, 90.));
            // The same animal keeps its place while the player walks.
            for w in habitats(&l, &t, (at + basis(v.direction).1 * 25.).normalize() * radius, 90.) {
                if let Some(o) = wild.iter().find(|o| o.id == w.id) { assert_eq!(*o, w); }
            }
            print!("wild {} ", wild.len());
            for w in &wild {
                assert!(l.road_near(w.frame.origin.normalize(), 6.).is_none());
                assert_eq!(t.sample(w.frame.origin).unwrap().water, WaterKind::Dry);
            }
        }
        println!();
    }
    #[test]
    #[ignore = "prints where the proof run finds anglers"]
    fn where_the_anglers_are() {
        let (t, l) = world(42, 2000.);
        let at: Vec<_> = l.villages().iter().map(|v| (v, village(&l, &t, v, &plots(&l, &t, v.id)).iter().any(|p| p.role == Role::ShoreAngler))).collect();
        for (v, _) in &at {
            let near = at.iter().filter(|a| a.1).map(|a| (a.0.ground_position.distance(v.ground_position) as i32, a.0.id.0)).min();
            println!("village {} nearest angler {near:?}", v.id.0);
        }
    }
    #[test]
    fn seed_1_small() { check(1, 1000.) }
    #[test]
    fn seed_2_medium() { check(2, 2000.) }
    #[test]
    fn seed_7_large() { check(7, 6250.) }
    #[test]
    fn seed_42_medium() { check(42, 2000.) }
    #[test]
    fn the_cook_stands_in_the_room_and_faces_the_worktop() {
        for (model, at, yaw) in super::super::models::KUECHEN {
            let d = CABIN_DATA.iter().find(|d| d.model == *model).unwrap_or_else(|| panic!("{model}"));
            let k = d.boxes.iter().find(|x| x.name == "Kueche").unwrap().bounds.map(f64::from);
            let look = DVec2::new(-yaw.sin(), -yaw.cos());
            // The bowl hangs over the worktop, right ahead.
            let bowl = DVec2::new(at.x, at.z) + look * 0.59;
            assert!(bowl.x > k[0] - 0.05 && bowl.x < k[1] + 0.05 && bowl.y > k[4] - 0.05 && bowl.y < k[5] + 0.05, "{model} {bowl} {k:?}");
            for b in d.boxes.iter().filter(|b| b.name != "Boden") {
                let b = b.bounds.map(f64::from);
                let gap = DVec2::new(b[0] - at.x, b[4] - at.z).max(DVec2::new(at.x - b[1], at.z - b[5])).max(DVec2::ZERO).length();
                assert!(gap > 0.2 || b[2] > at.y + 1.9 || b[3] < at.y + 0.05, "{model} {b:?} {gap}");
            }
        }
    }
}
