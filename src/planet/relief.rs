//! E95 – metric substrate. All queries are body-space and independent of the
//! render origin, hex chart and camera; E96 derives the initial column above it.
use super::{generator::{GeneratorSettings, TerrainGenerator}, grid::PlanetGrid};
use crate::{balancing::strata::{WorldProfile, ReliefSettings}, game::home_base::HomeBase};
use bevy::{math::DVec3, prelude::Resource};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReliefSample {
    pub direction: DVec3,
    pub ground_radius_m: f64,
    pub moisture: f64,
    pub latitude_abs: f64,
    pub below_coast_level: bool,
    /// 1 in the flat starter corridor, 0 in fully natural terrain.
    pub start_weight: f64,
    pub normal: DVec3,
}

/// Cache only exact normalized directions, never quantized positions. A miss
/// or eviction is merely a performance change, not a different terrain query.
pub struct ReliefCache {
    entries: BTreeMap<[u64; 3], ReliefSample>,
    max_entries: usize,
}
impl ReliefCache {
    pub fn new(max_entries: usize) -> Self {
        Self { entries: BTreeMap::new(), max_entries }
    }
    pub fn clear(&mut self) { self.entries.clear(); }
    pub fn len(&self) -> usize { self.entries.len() }
}

/// Immutable generation parameters, scoped to a single frozen round.
#[derive(Resource)]
pub struct ReliefWorld {
    generator: TerrainGenerator,
    settings: ReliefSettings,
    radius_m: f64,
    start_dir: DVec3,
    starter_depth_mm: u64,
    start_radius_m: f64,
}

fn normalized(direction: DVec3) -> Option<DVec3> {
    if !direction.is_finite() { return None; }
    let scale = direction.abs().max_element();
    (scale > 0.0).then(|| (direction / scale).normalize())
}

impl ReliefWorld {
    pub fn new(profile: &WorldProfile, grid: &PlanetGrid, home: &HomeBase) -> Result<Self,String> {
        let r = grid.radius();
        if !profile.radius_m.is_finite() || (r - profile.radius_m as f64).abs() > 1e-6 {
            return Err("Relief: Profilradius stimmt nicht mit PlanetGrid überein".into());
        }
        let settings = profile.strata.relief.clone();
        let gs = GeneratorSettings {
            relief_frequency: r / settings.grob_wellenlaenge_m,
            moisture_frequency: r / settings.feuchte_wellenlaenge_m,
            detail_frequency: r / settings.fein_wellenlaenge_m,
            detail_weight: settings.fein_anteil,
        };
        gs.validate().map_err(|k| format!("Relief: Generator-Einstellung {k} ungültig"))?;
        let start_dir = normalized(home.anchor).ok_or("Relief: ungültiger Basisanker")?;
        // Individually quantize each layer, identically to E96. The deck/ramp
        // geometry keeps its original reference sphere radius. No invisible
        // artificial step and no reshaping of the existing HomeBase resource.
        let starter_depth_mm = profile.strata.start.iter().try_fold(0u64, |sum,l| {
            let mm = (l.dicke_m * 1000.0).round();
            if !mm.is_finite() || mm < 1.0 || mm > u32::MAX as f64 { return None; }
            sum.checked_add(mm as u64)
        }).ok_or("Relief: ungültige Startschicht")?;
        let deck_extent = (home.spec.deck_length_m*0.5 + home.spec.ramp_length_m)
            .hypot(home.spec.deck_width_m*0.5) + home.spec.collision_radius_m;
        // On tiny technical test worlds HomeBase is disabled; don't flatten
        // an entire sphere to make the non-existent station fit.
        let start_radius_m = if home.enabled {
            if settings.start_korridor_radius_m + 1e-6 < deck_extent {
                return Err("Relief: Startkorridor deckt Basis/Rampe nicht vollständig ab".into());
            }
            settings.start_korridor_radius_m
        } else { settings.start_korridor_radius_m.min(r * 0.1) };
        if !(settings.start_uebergang_m > 0.0)
            || settings.hoehe_min_m > settings.hoehe_max_m
            || r + settings.hoehe_min_m <= 0.0
            || r - starter_depth_mm as f64 / 1000.0 <= 0.0 {
            return Err("Relief: ungültige Höhen oder Übergangsbreite".into());
        }
        Ok(Self {
            generator: TerrainGenerator::new(profile.seed.terrain(), gs),
            settings, radius_m:r, start_dir, starter_depth_mm, start_radius_m,
        })
    }

    pub fn radius_m(&self) -> f64 { self.radius_m }
    pub fn starter_depth_mm(&self) -> u64 { self.starter_depth_mm }
    pub fn start_direction(&self) -> DVec3 { self.start_dir }
    pub fn start_radius_m(&self) -> f64 { self.start_radius_m }

    fn blend(&self, dir: DVec3) -> f64 {
        // Chord length gives monotone smooth cap and avoids azimuth seams.
        let chord = (dir - self.start_dir).length() * self.radius_m;
        let t = ((chord - self.start_radius_m) / self.settings.start_uebergang_m)
            .clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    }
    fn height(&self, dir: DVec3) -> (f64,f64,f64) {
        let n = self.generator.sample(dir);
        let unit = (n.relief_unit + 1.0) * 0.5;
        let natural = self.radius_m + self.settings.hoehe_min_m
            + (self.settings.hoehe_max_m - self.settings.hoehe_min_m) * unit;
        let w = self.blend(dir);
        let start = self.radius_m - self.starter_depth_mm as f64 / 1000.0;
        (natural + (start-natural)*w, n.moisture_unit, w)
    }
    /// Fast stable ground height for inner-loop column generation.
    pub fn ground_radius(&self, direction: DVec3) -> Option<f64> {
        normalized(direction).map(|d| self.height(d).0)
    }
    pub fn start_weight(&self, direction: DVec3) -> Option<f64> {
        normalized(direction).map(|d| self.blend(d))
    }
    pub fn ground_moisture(&self, direction: DVec3) -> Option<(f64,f64)> {
        normalized(direction).map(|d| { let (r,m,_) = self.height(d); (r,m) })
    }

    /// The common bed-sample normal derives from the physical metric height,
    /// not from render triangles or a per-hex basis.
    pub fn sample(&self, direction: DVec3) -> Option<ReliefSample> {
        let dir = normalized(direction)?;
        let (ground_radius_m, moisture, start_weight) = self.height(dir);
        // Technical numerical differentiation distance (not gameplay setting):
        // small compared to a metre, large enough to avoid cancellation.
        let eps = (0.25/self.radius_m).clamp(1e-8, 0.02);
        let tx = dir.any_orthonormal_vector();
        let ty = dir.cross(tx).normalize();
        let point = |d:DVec3| { let d=d.normalize(); d * self.height(d).0 };
        let dx = point(dir + tx*eps) - point(dir - tx*eps);
        let dy = point(dir + ty*eps) - point(dir - ty*eps);
        let mut normal = dx.cross(dy).normalize_or(dir);
        if normal.dot(dir) < 0.0 { normal = -normal; }
        Some(ReliefSample { direction:dir, ground_radius_m, moisture, latitude_abs:dir.y.abs(), below_coast_level:ground_radius_m - self.radius_m <= self.settings.kueste_hoehe_m, start_weight, normal })
    }

    pub fn sample_cached(&self, direction:DVec3, cache:&mut ReliefCache) -> Option<ReliefSample> {
        let d = normalized(direction)?;
        let key = [d.x.to_bits(),d.y.to_bits(),d.z.to_bits()];
        if let Some(sample) = cache.entries.get(&key) { return Some(*sample); }
        let sample = self.sample(direction)?;
        if cache.max_entries > 0 {
            if cache.entries.len() >= cache.max_entries { cache.entries.clear(); }
            cache.entries.insert(key,sample);
        }
        Some(sample)
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::{balancing::Balancing, game::home_base::HomeBase, world_origin::WorldOrigin};
    use bevy::math::DVec2;

    fn world() -> (ReliefWorld, PlanetGrid, HomeBase) {
        let (b,s) = Balancing::parse_with_strata(include_str!("../../assets/balancing.toml"))
            .expect("bundled settings");
        let s=s.expect("new-world strata configured");
        let g=PlanetGrid::new(b.welt.radius_m as f64,b.welt.hex_ziel_m2);
        let h=HomeBase::preview(&g,&b.homebase);
        let p=s.freeze(crate::balancing::strata::WorldSeed(1234), &b.welt).unwrap();
        (ReliefWorld::new(&p,&g,&h).unwrap(),g,h)
    }
    #[test]
    fn starter_ice_top_exactly_meets_reference_sphere_and_ramp() {
        let (w,g,h)=world();
        for p in [h.anchor, h.point(DVec3::new(0.0,0.0,h.ramp_front_z())), h.point(DVec3::new(h.spec.deck_width_m*0.5,0.0,0.0))] {
            assert_eq!(w.start_weight(p),Some(1.0));
            let outer=w.ground_radius(p).unwrap() + w.starter_depth_mm() as f64 / 1000.0;
            assert_eq!(outer,g.radius());
        }
    }
    #[test]
    fn poles_pentagons_and_shared_directions_are_finite_and_chart_independent() {
        let (w,g,_)=world();
        for d in [DVec3::Y,DVec3::NEG_Y,DVec3::X,DVec3::Z] {
            let a=w.sample(d).unwrap();
            assert!(a.ground_radius_m.is_finite() && a.ground_radius_m>0.0);
            assert!(a.normal.is_finite() && a.normal.dot(a.direction)>0.0);
        }
        let pentagons:Vec<_>=g.ids().filter(|h|g.corners(*h).len()==5).collect();
        assert_eq!(pentagons.len(),12);
        for h in g.ids().take(17).chain(pentagons) {
            for &d in g.corners(h) {
                let local=g.to_local(h,d);
                let a=w.ground_radius(d).unwrap();
                let b=w.ground_radius(g.from_local(h,local)).unwrap();
                assert!((a-b).abs()<1e-6);
                if let Some(&n)=g.neighbors(h).iter().find(|&&n|g.corners(n).iter().any(|c|c.distance(d)<1e-10)) {
                    assert!((a-w.ground_radius(g.from_local(n,g.to_local(n,d))).unwrap()).abs()<1e-6);
                }
            }
        }
        assert!(w.sample(DVec3::ZERO).is_none());
        assert!(w.sample(DVec3::splat(f64::NAN)).is_none());
    }
    #[test]
    fn exact_cache_eviction_and_origin_change_do_not_change_ground() {
        let (a,g,_)=world();
        let (b,_,_)=world();
        let p=g.from_local(g.ids().nth(23).unwrap(),DVec2::new(3.0,5.0));
        let base=a.sample(p).unwrap();
        assert_eq!(base,b.sample(p).unwrap());
        let mut c=ReliefCache::new(1);
        assert_eq!(Some(base),a.sample_cached(p,&mut c));
        let origin=WorldOrigin(DVec3::new(1000.,2000.,-300.));
        let absolute=p*g.radius();
        let reconstructed=origin.0+(absolute-origin.0);
        assert!((base.ground_radius_m-a.sample(reconstructed).unwrap().ground_radius_m).abs()<1e-6);
        let _=a.sample_cached(DVec3::Y,&mut c);
        assert_eq!(Some(base),a.sample_cached(p,&mut c));
        assert_eq!(c.len(),1);
    }
}
