//! E80: persistenter, autoritativer Stationsanker und begehbare Flächen.
//! Modell und Kollision verwenden dieselbe lokale Basis: +Y außen, -Z zur
//! offenen Rampe, +X rechts. Keine Änderungen an Eis, Einkommen oder Feldern.
use crate::{
    automation::robots::Robots,
    balancing::Balancing,
    planet::grid::PlanetGrid,
    session::{PlayerState, Players, types::*},
    supply::{gas::GasNetwork, placement::Buildings},
    vehicles::fleet::Fleet,
};
use bevy::{
    math::{DVec2, DVec3},
    prelude::*,
};
use serde::{Deserialize, Serialize};

pub const REPLICA_KEY: &str = "homebase";

/// Maße werden vom Host in balancing.toml vorgegeben und im Rundenstand
/// gespeichert. Die Nominalwerte gehören zur E81-Modellreferenz.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HomeBaseSettings {
    pub deck_width_m: f64,
    pub deck_length_m: f64,
    pub deck_height_m: f64,
    pub deck_thickness_m: f64,
    pub ramp_width_m: f64,
    pub ramp_length_m: f64,
    pub post_width_m: f64,
    pub collision_radius_m: f64,
    pub step_height_m: f64,
    pub hangar_clear_height_m: f64,
    pub roof_thickness_m: f64,
    pub rail_height_m: f64,
    pub rail_thickness_m: f64,
    pub bench_width_m: f64,
    pub bench_depth_m: f64,
    pub bench_height_m: f64,
}
impl Default for HomeBaseSettings {
    fn default() -> Self {
        Self {
            deck_width_m: 12.,
            deck_length_m: 14.,
            deck_height_m: 2.8,
            deck_thickness_m: 0.25,
            ramp_width_m: 4.,
            ramp_length_m: 10.,
            post_width_m: 0.30,
            collision_radius_m: 0.35,
            step_height_m: 0.35,
            hangar_clear_height_m: 2.45,
            roof_thickness_m: 0.20,
            rail_height_m: 1.05,
            rail_thickness_m: 0.10,
            bench_width_m: 2.0,
            bench_depth_m: 0.80,
            bench_height_m: 1.10,
        }
    }
}
impl HomeBaseSettings {
    pub fn validate(&self) -> Result<(), String> {
        for (key, v) in [
            ("deck_width_m", self.deck_width_m),
            ("deck_length_m", self.deck_length_m),
            ("deck_height_m", self.deck_height_m),
            ("deck_thickness_m", self.deck_thickness_m),
            ("ramp_width_m", self.ramp_width_m),
            ("ramp_length_m", self.ramp_length_m),
            ("post_width_m", self.post_width_m),
            ("collision_radius_m", self.collision_radius_m),
            ("step_height_m", self.step_height_m),
            ("hangar_clear_height_m", self.hangar_clear_height_m),
            ("roof_thickness_m", self.roof_thickness_m),
            ("rail_height_m", self.rail_height_m),
            ("rail_thickness_m", self.rail_thickness_m),
            ("bench_width_m", self.bench_width_m),
            ("bench_depth_m", self.bench_depth_m),
            ("bench_height_m", self.bench_height_m),
        ] {
            if !v.is_finite() || v <= 0. {
                return Err(format!("homebase.{key}: muss positiv und endlich sein"));
            }
        }
        if self.deck_width_m < 5.0 || self.deck_length_m < 5.0 {
            return Err("homebase.deck_width_m/deck_length_m: Platz für zwei Spieler fehlt".into());
        }
        if self.deck_height_m - self.deck_thickness_m < 2.35 {
            return Err("homebase.deck_height_m: Kopffreiheit unter dem Deck muss mindestens 2,35 m betragen".into());
        }
        if self.ramp_width_m < 2.4 || self.ramp_width_m > self.deck_width_m {
            return Err("homebase.ramp_width_m: zwischen 2,4 m und Deckbreite".into());
        }
        if self.ramp_length_m < self.deck_height_m * 2.7 {
            return Err("homebase.ramp_length_m: Rampe ist zu steil".into());
        }
        if self.post_width_m > self.deck_width_m.min(self.deck_length_m) * 0.1 {
            return Err("homebase.post_width_m: Stützen zu breit".into());
        }
        if self.collision_radius_m > 0.6 || self.step_height_m > 0.5 {
            return Err(
                "homebase.collision_radius_m/step_height_m: Spielfigur oder Aufstieg zu groß"
                    .into(),
            );
        }
        if self.hangar_clear_height_m < 2.35 {
            return Err("homebase.hangar_clear_height_m: mindestens 2,35m".into());
        }
        if self.bench_width_m > self.deck_width_m * 0.25
            || self.bench_depth_m > self.deck_length_m * 0.3
            || self.bench_height_m >= self.hangar_clear_height_m
        {
            return Err("homebase.bench_width_m/depth_m/height_m: Werkbank passt nicht".into());
        }
        Ok(())
    }
    fn span(&self) -> f64 {
        (self.deck_length_m + self.ramp_length_m).max(self.deck_width_m)
    }
}

/// Stable in save + snapshot. Uninitialisiert ist ausschließlich der
/// Migrationsmarker älterer Saves; kleine technische Testwelten dürfen ohne
/// geometrisch unmögliche Station laufen.
#[derive(Resource, Clone, Debug, Serialize, Deserialize)]
pub struct HomeBase {
    pub initialized: bool,
    pub enabled: bool,
    pub anchor: DVec3,  // unit outward
    pub forward: DVec3, // unit tangent, towards -Z exit
    pub radius_m: f64,
    pub spec: HomeBaseSettings,
    /// Reconstructed from the validated paid stage and exact native layout.
    /// Never change the historic HomeBase wire/save fields.
    #[serde(skip)]
    expansion: StationCollision,
}
impl Default for HomeBase {
    fn default() -> Self {
        Self {
            initialized: false,
            enabled: false,
            anchor: DVec3::Y,
            forward: DVec3::NEG_Z,
            radius_m: 1_000.,
            spec: Default::default(),
            expansion: StationCollision::default(),
        }
    }
}
/// Canonical collision contract for the paid module. It is installed only
/// after native imported collider verification; never a polygonal envelope
/// substituted for a building or a persistent independent world owner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StationCollision {
    pub shapes: Vec<StationShape>,
    pub reservations: Vec<crate::models::base_workshop::LocalBounds>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct StationShape {
    pub collider: String,
    pub bounds: crate::models::base_workshop::LocalBounds,
    /// y(z)=intercept+slope*z for the actual upper ramp surface, thickness.
    pub ramp: Option<(f64, f64, f64)>,
    pub wall: bool,
}
impl StationShape {
    pub fn top(&self, z: f64) -> f64 {
        self.ramp.map_or(self.bounds.max.y, |(s, i, _)| i + s * z)
    }
    pub fn bottom(&self, z: f64) -> f64 {
        self.ramp
            .map_or(self.bounds.min.y, |(_, _, t)| self.top(z) - t)
    }
    fn slab(&self, base: &HomeBase, dir: DVec3) -> Option<Slab> {
        let up = dir.try_normalize()?;
        let dy = up.dot(base.anchor);
        if dy < 0.7 {
            return None;
        }
        let x = up.dot(base.right());
        let z = up.dot(base.back());
        let r = base.radius_m;
        let (s, i, t) =
            self.ramp
                .unwrap_or((0., self.bounds.max.y, self.bounds.max.y - self.bounds.min.y));
        let den = dy - s * z;
        if den <= 0.05 {
            return None;
        }
        let top = (r + i) / den;
        let lx = x * top;
        let lz = z * top;
        if lx >= self.bounds.min.x - 1e-8
            && lx <= self.bounds.max.x + 1e-8
            && lz >= self.bounds.min.z - 1e-8
            && lz <= self.bounds.max.z + 1e-8
        {
            Some(Slab {
                top: top - r,
                underside: (r + i - t) / den - r,
            })
        } else {
            None
        }
    }
}
impl StationCollision {
    fn flat(
        name: impl Into<String>,
        bounds: crate::models::base_workshop::LocalBounds,
        wall: bool,
    ) -> StationShape {
        StationShape {
            collider: name.into(),
            bounds,
            ramp: None,
            wall,
        }
    }
    fn post(name: String, a: DVec3, b: DVec3, width: f64) -> StationShape {
        let d = DVec3::new(width * 0.5, 0., width * 0.5);
        Self::flat(
            name,
            crate::models::base_workshop::LocalBounds {
                min: a.min(b) - d,
                max: a.max(b) + d,
            },
            true,
        )
    }
    pub fn workshop(plan: &crate::models::base_workshop::WorkshopPlan) -> Self {
        use crate::models::base_workshop::{LocalBounds, WorkshopZone};
        let spec = &plan.identity().spec;
        let toe = plan.anchors["Ramp_Toe"].y;
        let slope = (toe - plan.deck.max.y) / (plan.ramp.max.z - plan.ramp.min.z);
        let intercept = plan.deck.max.y - slope * plan.ramp.min.z;
        let roof = LocalBounds {
            min: DVec3::new(plan.deck.min.x, plan.roof_y, plan.deck.min.z),
            max: DVec3::new(
                plan.deck.max.x,
                plan.roof_y + spec.roof_thickness_m,
                plan.deck.max.z,
            ),
        };
        let mut shapes = vec![
            Self::flat("COL_Deck", plan.deck, false),
            StationShape {
                collider: "COL_Ramp".into(),
                bounds: plan.ramp,
                ramp: Some((slope, intercept, spec.deck_thickness_m)),
                wall: false,
            },
            Self::flat("COL_Roof", roof, false),
        ];
        if let Some(bench) = plan
            .zones
            .iter()
            .find(|z| z.kind == WorkshopZone::Workbench)
        {
            shapes.push(Self::flat("COL_Workbench", bench.bounds, true));
        }
        for (i, (a, b)) in plan.post_feet.iter().zip(plan.post_tops).enumerate() {
            shapes.push(Self::post(
                format!("COL_Post_{i}"),
                *a,
                b,
                spec.post_width_m,
            ));
        }
        // Both actual parking/deck and underside stay passable; swept zones
        // only reserve placement space and are NOT room-sized colliders.
        Self {
            shapes,
            reservations: plan.zones.iter().map(|z| z.bounds).collect(),
        }
    }
    pub fn hangar(plan: &crate::game::base_hangar::HangarPlan) -> Self {
        use crate::models::base_workshop::LocalBounds;
        let spec = &plan.identity().workshop.spec;
        let roof = LocalBounds {
            min: DVec3::new(
                plan.roof.min.x,
                plan.roof.max.y - spec.roof_thickness_m,
                plan.roof.min.z,
            ),
            max: plan.roof.max,
        };
        let mut shapes = vec![Self::flat("COL_Roof", roof, false)];
        for (i, (a, b)) in plan.posts.iter().enumerate() {
            shapes.push(Self::post(
                format!("COL_Post_{i}"),
                *a,
                *b,
                spec.post_width_m,
            ));
        }
        Self {
            shapes,
            reservations: std::iter::once(plan.roof)
                .chain(plan.bays.values().map(|b| b.corridor))
                .collect(),
        }
    }
    pub fn append(&mut self, other: Self) {
        self.shapes.extend(other.shapes);
        self.reservations.extend(other.reservations);
    }
}
#[derive(Clone, Copy)]
struct Occupied {
    pos: DVec3,
    clearance: f64,
}
#[derive(Clone, Copy, Debug)]
struct Slab {
    top: f64,
    underside: f64,
}

impl HomeBase {
    /// Rein visueller Menu-Anker der leeren Standardrunde.
    /// Weder repliziert noch persistiert; ein echter Start nutzt setup_base.
    pub fn preview(grid: &PlanetGrid, spec: &HomeBaseSettings) -> Self {
        Self::find(grid, spec, &[]).expect("freie Homebase-Vorschau")
    }

    pub fn right(&self) -> DVec3 {
        self.forward.cross(self.anchor).normalize_or(DVec3::X)
    }
    pub fn back(&self) -> DVec3 {
        -self.forward
    }
    pub fn origin(&self) -> DVec3 {
        self.anchor * self.radius_m
    }
    /// E81 Modellroot: +X rechts, +Y lokal oben, +Z Hinterseite.
    pub fn rotation(&self) -> Quat {
        Quat::from_mat3(&Mat3::from_cols(
            self.right().as_vec3(),
            self.anchor.as_vec3(),
            self.back().as_vec3(),
        ))
    }
    pub fn point(&self, local: DVec3) -> DVec3 {
        self.origin() + self.right() * local.x + self.anchor * local.y + self.back() * local.z
    }
    pub fn local(&self, absolute: DVec3) -> DVec3 {
        let d = absolute - self.origin();
        DVec3::new(d.dot(self.right()), d.dot(self.anchor), d.dot(self.back()))
    }
    pub fn ramp_front_z(&self) -> f64 {
        -self.spec.deck_length_m * 0.5 - self.spec.ramp_length_m
    }
    /// Maximal 3 cm Überdeckung am Rampenfuß auch am seitlichen Rand.
    /// Bei R=1000m und Nominalgeometrie ca. -0,177m.
    pub fn ramp_toe_y(&self) -> f64 {
        let d2 = self.ramp_front_z().powi(2) + (self.spec.ramp_width_m * 0.5).powi(2);
        (self.radius_m * self.radius_m - d2).max(0.).sqrt() - self.radius_m - 0.03
    }
    pub fn deck_half_width(&self) -> f64 {
        self.spec.deck_width_m * 0.5
    }
    pub fn deck_half_length(&self) -> f64 {
        self.spec.deck_length_m * 0.5
    }
    pub fn roof_top_y(&self) -> f64 {
        self.spec.deck_height_m + self.spec.hangar_clear_height_m + self.spec.roof_thickness_m
    }
    pub fn workbench_center(&self) -> DVec2 {
        DVec2::new(
            -self.spec.deck_width_m * 4.4 / 12.,
            self.spec.deck_length_m * 4.5 / 14.,
        )
    }
    pub fn post_centers(&self) -> [DVec2; 4] {
        let inset = self.spec.post_width_m * 0.5 + 0.20;
        let x = self.deck_half_width() - inset;
        let z = self.deck_half_length() - inset;
        [
            DVec2::new(-x, -z),
            DVec2::new(x, -z),
            DVec2::new(-x, z),
            DVec2::new(x, z),
        ]
    }

    fn from_frame(
        radius_m: f64,
        spec: HomeBaseSettings,
        anchor: DVec3,
        forward: DVec3,
        enabled: bool,
    ) -> Self {
        let anchor = anchor.normalize_or(DVec3::Y);
        let forward = forward
            .reject_from_normalized(anchor)
            .normalize_or(anchor.any_orthonormal_vector());
        Self {
            initialized: true,
            enabled,
            anchor,
            forward,
            radius_m,
            spec,
            expansion: StationCollision::default(),
        }
    }
    fn canonical(grid: &PlanetGrid, spec: &HomeBaseSettings) -> (DVec3, DVec3) {
        let home = grid
            .ids()
            .find(|&id| grid.neighbors(id).len() == 6)
            .unwrap_or_default();
        let corners = grid.corners(home);
        let edge = (corners[0] + corners[1]).normalize();
        let center = grid.center(home);
        let inward =
            (center - edge * center.dot(edge)).normalize_or(center.any_orthonormal_vector());
        // Der Rampenfuß endet kurz vor der ersten sichtbaren Feldkante.
        let distance = (spec.deck_length_m * 0.5 + spec.ramp_length_m + 3.0)
            .min(0.8 * edge.angle_between(center) * grid.radius());
        let angle = distance / grid.radius();
        let (sin, cos) = angle.sin_cos();
        let anchor = (edge * cos + inward * sin).normalize();
        let forward = (edge - anchor * edge.dot(anchor)).normalize_or(-inward);
        (anchor, forward)
    }
    fn find(
        grid: &PlanetGrid,
        spec: &HomeBaseSettings,
        occupied: &[Occupied],
    ) -> Result<Self, String> {
        let r = grid.radius();
        let (anchor, forward) = Self::canonical(grid, spec);
        if r < spec.span() * 2.5 {
            // E13/E29 verwenden echte Kleinstkugeln (0,5 bzw. 5m) als
            // Prüfstand. Darauf passt keine begehbare, kopffreie 24m-Station.
            return Ok(Self::from_frame(r, spec.clone(), anchor, forward, false));
        }
        let candidate = |u: DVec3, f: DVec3| Self::from_frame(r, spec.clone(), u, f, true);
        let first = candidate(anchor, forward);
        if first.is_free(occupied) {
            return Ok(first);
        }
        // Belegte Altsaves: stabiles, deterministisches Ausweichen ohne
        // Standortänderung bestehender Spieler, Maschinen oder Bauten.
        let tangent = anchor.any_orthonormal_vector();
        let lateral = anchor.cross(tangent);
        for ring in 1..=16 {
            let d = ring as f64 * spec.span() * 1.35;
            if d > r * std::f64::consts::PI * 0.75 {
                break;
            }
            let (s, c) = (d / r).sin_cos();
            for sector in 0..24 {
                let (s2, c2) = (std::f64::consts::TAU * sector as f64 / 24.).sin_cos();
                let up = (anchor * c + (tangent * c2 + lateral * s2) * s).normalize();
                let base = candidate(up, forward);
                if base.is_free(occupied) {
                    return Ok(base);
                }
            }
        }
        // Auch sehr stark bebaute Altwelten bekommen eine Chance außerhalb
        // der ersten Gegend.
        for hex in grid.ids() {
            let u = grid.center(hex);
            let base = candidate(u, grid.basis(hex).0);
            if base.is_free(occupied) {
                return Ok(base);
            }
        }
        Err("Homebase: Kein freier Stationsstandort im Altspielstand; alter Spielstand bleibt unverändert.".into())
    }
    /// Vollständiger reservierter Stationsgrundriss inkl. Rampe. Neue Bauten
    /// und Fahrzeug-Stellplätze sollen hier nicht ins Modell schneiden.
    /// Der Boden selbst bleibt zum Auftauen und Begehen frei.
    pub(crate) fn set_station_collision(&mut self, next: StationCollision) {
        self.expansion = next;
    }
    pub(crate) fn station_collision(&self) -> &StationCollision {
        &self.expansion
    }
    /// Existing E109 wheel/contact owner can query the paid actual platform
    /// at each existing contact sample, using *its* step allowance and current
    /// contact elevation. A roof above an actor cannot become the road floor.
    pub fn station_vehicle_floor(
        &self,
        dir: DVec3,
        previous_contact_height_m: f64,
        terrain_height_m: f64,
        max_step_m: f64,
    ) -> f64 {
        if !self.enabled
            || !previous_contact_height_m.is_finite()
            || !terrain_height_m.is_finite()
            || !max_step_m.is_finite()
            || max_step_m < 0.
        {
            return terrain_height_m;
        }
        self.expansion
            .shapes
            .iter()
            .filter(|s| !s.wall && matches!(s.collider.as_str(),"COL_Deck"|"COL_Ramp"))
            .filter_map(|s| s.slab(self, dir))
            .filter(|surface| surface.top <= previous_contact_height_m + max_step_m + 0.001)
            .map(|surface| surface.top)
            .fold(terrain_height_m, f64::max)
    }
    /// Preserve real swept vehicle obstruction from actual imported, paid
    /// posts/workbench/roof/ramp. Inputs are existing actor root path and
    /// measured hull envelope from the real vehicle controller; no invented
    /// fleet coordinate or teleport. Conservative on huge invalid leaps.
    /// Conservative finite bounds of the paid canonical collision set. No
    /// reservations/parking corridors are solids. Broadphase excludes far
    /// terrain from station-aware support/sweep work.
    pub(crate) fn station_collision_extent_m(&self)->Option<f64>{
        if !self.enabled || self.expansion.shapes.is_empty(){return None;}
        Some(self.expansion.shapes.iter().map(|s|{
            let x=s.bounds.min.x.abs().max(s.bounds.max.x.abs());
            let z=s.bounds.min.z.abs().max(s.bounds.max.z.abs()); x.hypot(z)
        }).fold(0.,f64::max))
    }
    /// Real model envelope in body coordinates (+X right,+Y normal,-Z forward)
    /// transformed into the exact base chart. The existing E109 swept path
    /// invokes this at every accepted step, not just at a distant destination.
    /// The fitted support-plane is allowed to rest on a real deck/ramp; a
    /// slab above that plane remains a solid (including its underside).
    pub(crate) fn station_model_clearance(
        &self,pos:DVec3,forward:DVec3,normal:DVec3,min:DVec3,max:DVec3
    )->bool{
        if self.station_collision_extent_m().is_none(){return true;}
        if !pos.is_finite()||!forward.is_finite()||!normal.is_finite()||!min.is_finite()||!max.is_finite()
            || min.cmpgt(max).any(){return false;}
        let Some(n)=normal.try_normalize()else{return false;};
        let Some(f)=(forward-n*forward.dot(n)).try_normalize()else{return false;};
        let right=f.cross(n);
        let mut a=DVec3::splat(f64::INFINITY);let mut b=-a;
        for x in [min.x,max.x]{for y in [min.y,max.y]{for z in [min.z,max.z]{
            let q=self.local(pos+right*x+n*y-f*z);a=a.min(q);b=b.max(q);
        }}}
        let origin=self.local(pos+n*min.y);
        let local_n=DVec3::new(n.dot(self.right()),n.dot(self.anchor),n.dot(self.back()));
        self.expansion.shapes.iter().all(|s|{
            let q=s.bounds;
            let x0=a.x.max(q.min.x);let x1=b.x.min(q.max.x);
            let z0=a.z.max(q.min.z);let z1=b.z.min(q.max.z);
            if x1<=x0+0.001||z1<=z0+0.001{return true;}
            let top=s.top(z0).max(s.top(z1));
            let bottom=s.bottom(z0).min(s.bottom(z1));
            if b.y<=bottom+0.001||a.y>=top-0.001{return true;}
            // The analytic support plane must be above the entire overlapped
            // floor patch. A sloping deck is not a whole vertical AABB.
            if !s.wall&&matches!(s.collider.as_str(),"COL_Deck"|"COL_Ramp")&&local_n.y>0.1{
                return [x0,x1].into_iter().all(|x|[z0,z1].into_iter().all(|z|{
                    let lower=origin.y-(local_n.x*(x-origin.x)+local_n.z*(z-origin.z))/local_n.y;
                    lower>=s.top(z)-0.025 // existing station contact skin, not class step inflation
                }));
            }
            false
        })
    }

    pub fn station_vehicle_clearance(
        &self,
        from: DVec3,
        to: DVec3,
        hull_radius_m: f64,
        height_m: f64,
    ) -> bool {
        if !self.enabled || self.expansion.shapes.is_empty() {
            return true;
        }
        if !from.is_finite()
            || !to.is_finite()
            || !hull_radius_m.is_finite()
            || hull_radius_m < 0.
            || !height_m.is_finite()
            || height_m <= 0.
        {
            return false;
        }
        let a = self.local(from);
        let b = self.local(to);
        if from.normalize_or_zero().dot(self.anchor) < 0.7
            && to.normalize_or_zero().dot(self.anchor) < 0.7
        {
            return true;
        }
        let steps = ((b - a).length() / 0.14).ceil().max(1.) as usize;
        if steps > 256 {
            return false;
        }
        let blocked = |p: DVec3| {
            self.expansion.shapes.iter().any(|s| {
                let q = s.bounds;
                if p.x + hull_radius_m <= q.min.x + 0.001
                    || p.x - hull_radius_m >= q.max.x - 0.001
                    || p.z + hull_radius_m <= q.min.z + 0.001
                    || p.z - hull_radius_m >= q.max.z - 0.001
                {
                    return false;
                }
                let z = p.z.clamp(q.min.z, q.max.z);
                let bottom = s.bottom(z);
                let top = s.top(z);
                p.y < top - 0.025 && p.y + height_m > bottom + 0.025
            })
        };
        let mut clear = !blocked(a);
        for i in 1..=steps {
            if blocked(a.lerp(b, i as f64 / steps as f64)) {
                if clear {
                    return false;
                }
            } else {
                clear = true;
            }
        }
        true
    }
    pub fn reserves_surface(&self, pos: DVec3, clearance_m: f64) -> bool {
        if !self.enabled || !pos.is_finite() || !clearance_m.is_finite() {
            return false;
        }
        let Some(up) = pos.try_normalize() else {
            return false;
        };
        // Expansion zones are actual purchased reservations, not solid rooms.
        if up.dot(self.anchor) >= 0.7 {
            let p = self.local(up * self.radius_m);
            let c = clearance_m.max(0.);
            if self.expansion.reservations.iter().any(|b| {
                p.x >= b.min.x - c && p.x <= b.max.x + c && p.z >= b.min.z - c && p.z <= b.max.z + c
            }) {
                return true;
            }
        }
        // Ferne Gegenpolpunkte projizieren sich nicht ins Stationsrechteck.
        let max = self.spec.span() + clearance_m.max(0.) * 2. + 4.;
        if up.angle_between(self.anchor) * self.radius_m > max {
            return false;
        }
        let p = self.local(up * self.radius_m);
        let c = clearance_m.max(0.);
        p.x.abs() <= self.deck_half_width() + c
            && p.z >= self.ramp_front_z() - c
            && p.z <= self.deck_half_length() + c
    }
    fn is_free(&self, occupied: &[Occupied]) -> bool {
        !occupied
            .iter()
            .any(|o| self.reserves_surface(o.pos, o.clearance + 0.8))
    }
    fn planar_slab(
        &self,
        dir: DVec3,
        top_y: f64,
        thickness: f64,
        center: DVec2,
        half: DVec2,
    ) -> Option<Slab> {
        if !self.enabled {
            return None;
        }
        let up = dir.try_normalize()?;
        let dy = up.dot(self.anchor);
        if dy < 0.7 {
            return None;
        }
        let r = self.radius_m;
        let t = (r + top_y) / dy;
        let p = DVec2::new(up.dot(self.right()) * t, up.dot(self.back()) * t) - center;
        if p.x.abs() <= half.x + 1e-9 && p.y.abs() <= half.y + 1e-9 {
            Some(Slab {
                top: t - r,
                underside: (r + top_y - thickness) / dy - r,
            })
        } else {
            None
        }
    }
    fn base_slab(&self, dir: DVec3) -> Option<Slab> {
        let half = DVec2::new(self.deck_half_width(), self.deck_half_length());
        if let Some(deck) = self.planar_slab(
            dir,
            self.spec.deck_height_m,
            self.spec.deck_thickness_m,
            DVec2::ZERO,
            half,
        ) {
            return Some(deck);
        }
        if !self.enabled {
            return None;
        }
        let up = dir.try_normalize()?;
        let dy = up.dot(self.anchor);
        if dy < 0.7 {
            return None;
        }
        let x = up.dot(self.right());
        let z = up.dot(self.back());
        let r = self.radius_m;
        // Schnitt des radialen Spielstrahls mit der geraden Rampenplatte.
        let toe = self.ramp_toe_y();
        let z0 = self.ramp_front_z();
        let slope = (self.spec.deck_height_m - toe) / self.spec.ramp_length_m;
        let den = dy - slope * z;
        if den <= 0.05 {
            return None;
        }
        let t = (r + toe - slope * z0) / den;
        let lx = t * x;
        let lz = t * z;
        if lx.abs() <= self.spec.ramp_width_m * 0.5 + 1e-9
            && lz >= z0 - 1e-9
            && lz <= -self.deck_half_length() + 1e-9
        {
            Some(Slab {
                top: (t - r).max(0.),
                underside: (r + toe - slope * z0 - self.spec.deck_thickness_m) / den - r,
            })
        } else {
            None
        }
    }
    fn slabs(&self, dir: DVec3) -> impl Iterator<Item = Option<Slab>> + '_ {
        [
            self.base_slab(dir),
            self.planar_slab(
                dir,
                self.roof_top_y(),
                self.spec.roof_thickness_m,
                DVec2::ZERO,
                DVec2::new(self.deck_half_width(), self.deck_half_length()),
            ),
            self.planar_slab(
                dir,
                self.spec.deck_height_m + self.spec.bench_height_m,
                self.spec.bench_height_m,
                self.workbench_center(),
                DVec2::new(self.spec.bench_width_m * 0.5, self.spec.bench_depth_m * 0.5),
            ),
        ]
        .into_iter()
        .chain(self.expansion.shapes.iter().map(move |s| s.slab(self, dir)))
    }
    /// E83 Fußunterstützung in Metern ÜBER der Planetenkugel.
    /// Landung oberhalb, kleine stetige Rampenschritte; niemals vom
    /// Boden unter einer hohen Platte auf deren Oberseite springen.
    pub fn support_floor(
        &self,
        old_dir: DVec3,
        new_dir: DVec3,
        previous_height_above_planet_m: f64,
    ) -> f64 {
        // Preserve the legacy surface-mode floor exactly.
        self.support_floor_on_terrain(old_dir, new_dir, previous_height_above_planet_m, 0.0, 0.0)
    }

    /// The eligible slab top, relative to the reference radius. None means
    /// genuinely no platform. In a crater that is distinct from height 0.
    /// All input heights are signed; the old terrain is authoritative.
    pub fn eligible_platform_floor(
        &self,
        old_dir: DVec3,
        new_dir: DVec3,
        previous_height_m: f64,
        old_terrain_height_m: f64,
    ) -> Option<f64> {
        let previous = previous_height_m.max(old_terrain_height_m);
        let old = self
            .slabs(old_dir)
            .into_iter()
            .flatten()
            .filter(|s| previous >= s.top - 0.015)
            .map(|s| s.top)
            .fold(old_terrain_height_m, f64::max);
        let near_old = previous < old_terrain_height_m + 0.03 || (previous - old).abs() < 0.05;
        let walked = old_dir.angle_between(new_dir) * self.radius_m > 1e-6;
        self.slabs(new_dir)
            .into_iter()
            .flatten()
            .filter(|s| {
                previous >= s.top - 0.015
                    || (near_old && walked && s.top - previous <= self.spec.step_height_m)
            })
            .map(|s| s.top)
            .max_by(f64::total_cmp)
    }

    pub fn support_floor_on_terrain(
        &self,
        old_dir: DVec3,
        new_dir: DVec3,
        previous_height_m: f64,
        old_terrain_height_m: f64,
        new_terrain_height_m: f64,
    ) -> f64 {
        self.eligible_platform_floor(old_dir, new_dir, previous_height_m, old_terrain_height_m)
            .map_or(new_terrain_height_m, |slab| slab.max(new_terrain_height_m))
    }
    fn local_body(&self, dir: DVec3, feet: f64) -> Option<DVec3> {
        if !self.enabled {
            return None;
        }
        let u = dir.try_normalize()?;
        if u.dot(self.anchor) < 0.7 {
            return None;
        }
        Some(self.local(u * (self.radius_m + feet)))
    }
    fn post_collision(&self, dir: DVec3, feet: f64, body: f64) -> bool {
        let Some(p) = self.local_body(dir, feet) else {
            return false;
        };
        let c = self.spec.collision_radius_m;
        if self.expansion.shapes.iter().any(|s| {
            s.wall
                && p.x > s.bounds.min.x - c
                && p.x < s.bounds.max.x + c
                && p.z > s.bounds.min.z - c
                && p.z < s.bounds.max.z + c
                && p.y < s.bounds.max.y - 0.02
                && p.y + body > s.bounds.min.y + 0.03
        }) {
            return true;
        }
        if p.y >= self.roof_top_y() - 0.02 || p.y + body <= 0. {
            return false;
        }
        let local = DVec2::new(p.x, p.z);
        let r = self.spec.post_width_m * 0.5 + self.spec.collision_radius_m;
        self.post_centers()
            .iter()
            .any(|c| (local.x - c.x).abs() < r && (local.y - c.y).abs() < r)
    }
    fn rail_collision(&self, dir: DVec3, feet: f64, body: f64) -> bool {
        let Some(p) = self.local_body(dir, feet) else {
            return false;
        };
        let r = self.spec.rail_thickness_m * 0.5 + self.spec.collision_radius_m;
        let rail_height = self.spec.rail_height_m;
        let intersects = |base: f64| p.y < base + rail_height && p.y + body > base + 0.02;
        let x = self.deck_half_width();
        let z = self.deck_half_length();
        let ramp_x = self.spec.ramp_width_m * 0.5;
        let deck_side = (p.x.abs() - x).abs() < r && p.z.abs() < z + r;
        let deck_back = (p.z - z).abs() < r && p.x.abs() < x + r;
        let front_segments =
            (p.z + z).abs() < r && p.x.abs() > ramp_x + 0.1 - r && p.x.abs() < x + r;
        if intersects(self.spec.deck_height_m) && (deck_side || deck_back || front_segments) {
            return true;
        }
        if (p.x.abs() - (ramp_x + 0.1)).abs() < r && p.z >= self.ramp_front_z() - r && p.z <= -z + r
        {
            let u = ((p.z - self.ramp_front_z()) / self.spec.ramp_length_m).clamp(0., 1.);
            let ramp_y = self.ramp_toe_y() + (self.spec.deck_height_m - self.ramp_toe_y()) * u;
            return intersects(ramp_y);
        }
        false
    }
    pub fn blocks_horizontal(
        &self,
        old_dir: DVec3,
        new_dir: DVec3,
        feet_height_m: f64,
        body_height_m: f64,
    ) -> bool {
        self.blocks_horizontal_on_terrain(old_dir, new_dir, feet_height_m, body_height_m, 0.0)
    }

    pub fn blocks_horizontal_on_terrain(
        &self,
        old_dir: DVec3,
        new_dir: DVec3,
        feet_height_m: f64,
        body_height_m: f64,
        old_terrain_height_m: f64,
    ) -> bool {
        if !self.enabled {
            return false;
        }
        let solid = |dir: DVec3| {
            if self.post_collision(dir, feet_height_m, body_height_m)
                || self.rail_collision(dir, feet_height_m, body_height_m)
            {
                return true;
            }
            let support = self.support_floor_on_terrain(
                old_dir,
                dir,
                feet_height_m,
                old_terrain_height_m,
                old_terrain_height_m,
            );
            self.slabs(dir).into_iter().flatten().any(|s| {
                feet_height_m < s.top - 0.02
                    && feet_height_m + body_height_m > s.underside + 0.03
                    && support < s.top - 0.02
            })
        };
        // Abtastung der kurzen tatsächlichen Bewegungsstrecke, um Geländer
        // und Stützen auch bei Jetpack-Tempo nicht zu durchtunneln.
        let old = old_dir.normalize_or(self.anchor);
        let new = new_dir.normalize_or(old);
        let mut clear = !solid(old);
        let steps = ((old.angle_between(new) * self.radius_m / 0.14).ceil() as usize).clamp(1, 64);
        for i in 1..=steps {
            let dir = old.lerp(new, i as f64 / steps as f64).normalize_or(new);
            if solid(dir) {
                if clear {
                    return true;
                }
            } else {
                clear = true;
            }
        }
        false
    }
    /// Niedrigste erreichbare Unterseite oberhalb der alten Füße;
    /// E83 stoppt dort positive vertikale Geschwindigkeit.
    pub fn headroom_limit(
        &self,
        dir: DVec3,
        previous_feet_height_m: f64,
        body_height_m: f64,
    ) -> Option<f64> {
        self.headroom_limit_on_terrain(dir, previous_feet_height_m, body_height_m, 0.0)
    }

    pub fn headroom_limit_on_terrain(
        &self,
        dir: DVec3,
        previous_feet_height_m: f64,
        body_height_m: f64,
        terrain_height_m: f64,
    ) -> Option<f64> {
        self.slabs(dir)
            .into_iter()
            .flatten()
            .filter(|s| {
                previous_feet_height_m < s.top - 0.025
                    && previous_feet_height_m < s.underside - 0.015
            })
            .map(|s| (s.underside - body_height_m).max(terrain_height_m))
            .min_by(f64::total_cmp)
    }
    fn deck_pose(&self, x: f64, z: f64) -> PlayerPose {
        let pos = self.point(DVec3::new(x, self.spec.deck_height_m, z));
        let up = pos.normalize();
        let ahead = self
            .forward
            .reject_from_normalized(up)
            .normalize_or(self.forward);
        PlayerPose {
            pos,
            look: (ahead - up * 0.1763).normalize(),
        } // ~10° abwärts: Horizont und Ausstieg sichtbar
    }
    pub fn spawn(&self, grid: &PlanetGrid, players: &Players, id: PlayerId) -> PlayerPose {
        if !self.enabled {
            return super::round::spawn_pose(grid, id);
        }
        let x = (self.spec.deck_width_m / 6.).min(self.spec.ramp_width_m * 0.30);
        let z = self.spec.deck_length_m / 7.;
        let first = if id == PlayerId::HOST { -x } else { x };
        // Der andere darf die ursprüngliche Startposition inzwischen belegen.
        let candidates = [
            (first, z),
            (-first, z),
            (0., z + 1.),
            (first, -z),
            (-first, -z),
            (0., -z - 1.),
        ];
        for (x, z) in candidates {
            let pose = self.deck_pose(
                x,
                z.clamp(-self.deck_half_length() + 1., self.deck_half_length() - 1.),
            );
            if players
                .0
                .iter()
                .all(|p| p.id == id || !p.connected || p.pose.pos.distance(pose.pos) >= 1.2)
            {
                return pose;
            }
        }
        // Zweiter Spieler kann nicht alle sechs freien Plätze besetzen;
        // für einen inkonsistenten Fremdstand bleibt der Rampenausgang.
        let dir = self
            .point(DVec3::new(0., self.ramp_toe_y(), self.ramp_front_z() - 2.))
            .normalize();
        PlayerPose {
            pos: dir * self.radius_m,
            look: (self.forward.reject_from_normalized(dir) - dir * 0.1763).normalize(),
        }
    }
    /// Flug-/Eingabereste zurücksetzen, eine sichere Deck-/Bodenposition
    /// bleibt erhalten. Fahrzeugpassagiere behalten ihre Sitzposition.
    pub fn reset_player(&self, p: &mut PlayerState) {
        self.reset_player_on_terrain(p, self.radius_m);
    }

    /// Disconnected/on-foot reset uses actual terrain radius (including
    /// trenches). Platforms retain their existing safe slab/post checks.
    pub fn reset_player_on_terrain(&self, p: &mut PlayerState, terrain_radius_m: f64) {
        p.motion.reset();
        p.using_tool = false;
        if p.vehicle.is_some() {
            return;
        }
        let dir = p.pose.pos.normalize_or(self.anchor);
        if !terrain_radius_m.is_finite() || terrain_radius_m <= 0.0 {
            return; // the caller must supply a valid current terrain sample
        }
        let terrain_height = terrain_radius_m - self.radius_m;
        let previous = (p.pose.pos.length() - self.radius_m).max(terrain_height);
        let floor =
            self.support_floor_on_terrain(dir, dir, previous, terrain_height, terrain_height);
        let body = 1.85;
        let unsafe_slab = self
            .slabs(dir)
            .into_iter()
            .flatten()
            .any(|s| floor < s.top - 0.025 && floor + body > s.underside + 0.03);
        if self.post_collision(dir, floor, body)
            || self.rail_collision(dir, floor, body)
            || unsafe_slab
        {
            // Ausschließlich ungültige Durchdringungen reparieren.
            let side = if p.id == PlayerId::HOST { -1. } else { 1. };
            p.pose = self.deck_pose(
                side * (self.spec.deck_width_m / 6.).min(self.spec.ramp_width_m * 0.30),
                self.spec.deck_length_m / 7.,
            );
        } else {
            let next = dir * (self.radius_m + floor);
            // Rein numerische Normalisierung soll sicheren Altstand nicht verschieben.
            if next.distance_squared(p.pose.pos) > 1e-16 {
                p.pose.pos = next;
            }
        }
        p.using_tool = false;
    }
    pub(crate) fn prepare_loaded(
        states: &mut World,
        values: &Balancing,
        grid: &PlanetGrid,
    ) -> Result<(), String> {
        prepare_loaded(states, values, grid)
    }
    pub fn validate(&self, grid: &PlanetGrid, settings: &HomeBaseSettings) -> Result<(), String> {
        if !self.initialized {
            return Err("Homebase: Stationsanker nicht initialisiert".into());
        }
        if !self.radius_m.is_finite()
            || (self.radius_m - grid.radius()).abs() > 1e-7
            || self.spec != *settings
            || !self.anchor.is_finite()
            || !self.forward.is_finite()
            || (self.anchor.length_squared() - 1.).abs() > 1e-8
            || (self.forward.length_squared() - 1.).abs() > 1e-8
            || self.anchor.dot(self.forward).abs() > 1e-8
            || self.enabled != (grid.radius() >= settings.span() * 2.5)
        {
            return Err(
                "Homebase: Stationsanker, Maße oder Planetenradius passen nicht zur Runde".into(),
            );
        }
        settings.validate()
    }
}
/// Runden-Neustart nach Replication-Reset. Kein Eis-/Ledger-Zugriff.
pub(crate) fn setup_base(
    grid: Res<PlanetGrid>,
    values: Res<Balancing>,
    mut base: ResMut<HomeBase>,
) {
    let occupied: Vec<_> = if super::round::demo_requested() {
        vec![Occupied {
            pos: super::round::spawn_pose(&grid, PlayerId::HOST).pos,
            clearance: 4.,
        }]
    } else {
        Vec::new()
    };
    *base = HomeBase::find(&grid, &values.homebase, &occupied).expect("freie neue Homebase");
    if !base.enabled {
        debug!(
            "Homebase passt nicht auf technische Kleinstkugel: Radius {}",
            grid.radius()
        );
    }
}
/// Aufgerufen vom autoritativen Host bei Erstbeitritt (oder Fallback
/// in technischen Apps mit minimaler Pluginliste).
pub fn spawn_for(world: &World, id: PlayerId) -> PlayerPose {
    let grid = world.resource::<PlanetGrid>();
    if let Some(base) = world.get_resource::<HomeBase>() {
        base.spawn(grid, world.resource::<Players>(), id)
    } else {
        super::round::spawn_pose(grid, id)
    }
}
/// Alten Stand nur vor dem Installieren auf einem separaten Staging-World
/// prüfen. Die Legacy-Migration stellt dafür HomeBase::default() als
/// ausdrücklichen uninitialisierten persistenten Blob bereit.
pub(crate) fn prepare_loaded(
    states: &mut World,
    values: &Balancing,
    grid: &PlanetGrid,
) -> Result<(), String> {
    let rebuild = states
        .get_resource::<HomeBase>()
        .is_none_or(|b| !b.initialized);
    if rebuild {
        let mut occupied = Vec::new();
        if let Some(b) = states.get_resource::<Buildings>() {
            occupied.extend(b.all.values().map(|b| Occupied {
                pos: b.pos,
                clearance: values.versorgung.bauabstand_m,
            }));
        }
        if let Some(f) = states.get_resource::<Fleet>() {
            occupied.extend(f.all.values().map(|v| Occupied {
                pos: v.pos,
                clearance: v.kind.hull_radius_m(),
            }));
        }
        if let Some(r) = states.get_resource::<Robots>() {
            occupied.extend(r.all.values().map(|r| Occupied {
                pos: r.pos,
                clearance: 1.5,
            }));
        }
        if let Some(p) = states.get_resource::<Players>() {
            occupied.extend(p.0.iter().map(|p| Occupied {
                pos: p.pose.pos,
                clearance: 0.8,
            }));
        }
        if let Some(gas) = states.get_resource::<GasNetwork>() {
            occupied.extend(gas.fields.iter().map(|f| Occupied {
                pos: f.pos,
                clearance: 3.,
            }));
        }
        if occupied
            .iter()
            .any(|o| !o.pos.is_finite() || o.pos.length_squared() <= 0.)
        {
            return Err("Homebase: Ungültiger Altstandort".into());
        }
        states.insert_resource(HomeBase::find(grid, &values.homebase, &occupied)?);
    }
    states
        .resource::<HomeBase>()
        .validate(grid, &values.homebase)
}
/// Save/Rejoin Helfer: der Host darf vor dem Zurücksetzen den (auch
/// gegebenenfalls auf dem Deck stehenden) Stand sichern.
pub(crate) fn reset_player(world: &mut World, id: PlayerId) {
    let base = world.get_resource::<HomeBase>().cloned();
    let radius = world.resource::<PlanetGrid>().radius();
    if let Some(p) = world.resource_mut::<Players>().get_mut(id) {
        if let Some(base) = base {
            base.reset_player(p)
        } else {
            p.reset_motion(radius)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{economy::ledger::Ledger, planet::ice::IceWorld};
    fn base() -> (PlanetGrid, HomeBase) {
        let grid = PlanetGrid::new(1000., 20000.);
        let station = HomeBase::find(&grid, &Default::default(), &[]).unwrap();
        (grid, station)
    }
    fn dir(station: &HomeBase, x: f64, y: f64, z: f64) -> DVec3 {
        station.point(DVec3::new(x, y, z)).normalize()
    }
    #[test]
    fn zwei_startplaetze_auf_deck_achse_und_blick() {
        let (grid, base) = base();
        let mut players = Players::default();
        let host = base.spawn(&grid, &players, PlayerId::HOST);
        players.join(PlayerId::HOST, host);
        let guest = base.spawn(&grid, &players, PlayerId::GUEST);
        let h = base.local(host.pos);
        let g = base.local(guest.pos);
        assert!(h.x < 0. && g.x > 0. && host.pos.distance(guest.pos) > 2.);
        assert!((h.y - base.spec.deck_height_m).abs() < 1e-8);
        assert!((g.y - base.spec.deck_height_m).abs() < 1e-8);
        assert!(host.look.dot(base.forward) > 0.9);
        let height = guest.pos.length() - grid.radius();
        assert!(
            (base.support_floor(guest.pos.normalize(), guest.pos.normalize(), height) - height)
                .abs()
                < 1e-8
        );
        let mut guest_state = Players::default();
        guest_state.join(PlayerId::GUEST, guest);
        let g = guest_state.get_mut(PlayerId::GUEST).unwrap();
        base.reset_player(g);
        assert!(g.pose.pos.distance(guest.pos) < 1e-8);
    }
    #[test]
    fn volume_ground_below_reference_radius_and_platform_are_distinct() {
        let (grid, base) = base();
        let dir = -base.anchor;
        assert_eq!(base.eligible_platform_floor(dir, dir, -1.0, -2.0), None);
        assert_eq!(
            base.support_floor_on_terrain(dir, dir, -1.0, -2.0, -2.0),
            -2.0
        );
        assert_eq!(base.support_floor(dir, dir, 0.0), 0.0);
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: dir * (grid.radius() - 1.0),
                look: dir.any_orthonormal_vector(),
            },
        );
        let player = players.get_mut(PlayerId::HOST).unwrap();
        base.reset_player_on_terrain(player, grid.radius() - 2.0);
        assert!((player.pose.pos.length() - (grid.radius() - 2.0)).abs() < 1e-8);
        assert!(player.motion.grounded);
        let deck = base.deck_pose(0.0, 0.0);
        let up = deck.pos.normalize();
        let height = deck.pos.length() - grid.radius();
        let slab = base.eligible_platform_floor(up, up, height, -2.0).unwrap();
        assert!((slab - height).abs() < 1e-8);
        assert!((base.support_floor_on_terrain(up, up, height, -2.0, -2.0) - height).abs() < 1e-8);
    }

    #[test]
    fn rampenaufstieg_und_unterdeck_zugaenglich() {
        let (grid, base) = base();
        let mut old = dir(&base, 0., 0., base.ramp_front_z() - 1.);
        let mut h = 0.;
        let steps = ((base.spec.ramp_length_m + 2.) / 0.1).ceil() as usize;
        for i in 0..steps {
            let z = base.ramp_front_z() - 1. + i as f64 * 0.1;
            let new = dir(&base, 0., h, z);
            assert!(!base.blocks_horizontal(old, new, h, 1.85));
            let next = base.support_floor(old, new, h);
            assert!(
                (next - h).abs() < 0.2,
                "sprunghafter Rampenboden {h} -> {next}"
            );
            h = next;
            old = new;
        }
        assert!(h > 2.7, "Rampe endet nicht auf dem Deck: {h}");
        let below = dir(&base, 0., 0., 0.);
        assert_eq!(base.support_floor(below, below, 0.), 0.);
        assert!(!base.blocks_horizontal(dir(&base, 6.8, 0., 0.), below, 0., 1.85));
        assert!(base.headroom_limit(below, 0., 1.85).unwrap() > 0.5);
        let deck_height = base.support_floor(below, below, 4.);
        assert!(
            deck_height > 2.7,
            "Fallen von oben muss auf dem Deck landen"
        );
        let p = base.post_centers()[0];
        let toward = dir(&base, p.x, 0., p.y);
        assert!(base.blocks_horizontal(below, toward, 0., 1.85));
        // Die Geometrie liegt nur über der Eisfläche: beide Seiten des Decks
        // bleiben reale, unveränderte Planetenzellen.
        let ice = IceWorld::new(&grid, 98.);
        assert!(ice.is_ice(&grid, below));
    }
    #[test]
    fn altspielstand_belegt_kanonischen_anker_ohne_eis_oder_geldwirkung() {
        let values = Balancing::try_load().unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let original = HomeBase::find(&grid, &values.homebase, &[]).unwrap();
        let mut states = World::new();
        states.insert_resource(HomeBase::default());
        let mut buildings = Buildings::default();
        let loc = original.origin();
        buildings.all.insert(
            BuildingId(1),
            crate::supply::placement::Building {
                id: BuildingId(1),
                kind: BuildKind::Speicher,
                pos: loc,
                heading: original.forward,
            },
        );
        buildings.next = 1;
        states.insert_resource(buildings);
        let mut players = Players::default();
        let old = super::super::round::spawn_pose(&grid, PlayerId::HOST);
        players.join(PlayerId::HOST, old);
        states.insert_resource(players);
        let mut ledger = Ledger::default();
        ledger.money = 1234.56;
        states.insert_resource(ledger);
        let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        ice.apply(
            &grid,
            &[SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: old.pos.normalize(),
                    radius_m: 0.2,
                },
                thermal: None,
                max_area_m2: None,
            }],
        );
        let prior = ice.encode();
        assert!(ice.total_thawed_m2() > 0.0);
        let money = states.resource::<Ledger>().money;
        prepare_loaded(&mut states, &values, &grid).unwrap();
        let base = states.resource::<HomeBase>().clone();
        assert!(base.anchor.distance(original.anchor) > 1e-6);
        assert!(!base.reserves_surface(loc, values.versorgung.bauabstand_m));
        let mut players = states.resource_mut::<Players>();
        let p = players.get_mut(PlayerId::HOST).unwrap();
        base.reset_player(p);
        assert!(p.pose.pos.distance(old.pos) < 1e-7);
        drop(players);
        assert_eq!(states.resource::<Ledger>().money, money);
        assert_eq!(ice.encode(), prior);
        let before = postcard::to_stdvec(&base).unwrap();
        prepare_loaded(&mut states, &values, &grid).unwrap();
        assert_eq!(
            postcard::to_stdvec(states.resource::<HomeBase>()).unwrap(),
            before
        );
    }

    #[test]
    fn beide_spieler_geradeaus_rampe_hin_und_zurueck_dach_gelaender_werkbank() {
        let (grid, base) = base();
        let mut players = Players::default();
        for id in [PlayerId::HOST, PlayerId::GUEST] {
            let spawn = base.spawn(&grid, &players, id);
            players.join(id, spawn);
            let mut old = spawn.pos.normalize();
            let x = base.local(spawn.pos).x;
            let z0 = base.local(spawn.pos).z;
            let mut h = spawn.pos.length() - grid.radius();
            let end = base.ramp_front_z() - 1.;
            let n = ((z0 - end) / 0.1).ceil() as usize;
            for step in (0..=n).chain((0..n).rev()) {
                let z = z0 + (end - z0) * step as f64 / n as f64;
                let next = dir(&base, x, h, z);
                assert!(
                    !base.blocks_horizontal(old, next, h, 1.85),
                    "Rampengang blockiert: x={x}, z={z}, h={h}"
                );
                let floor = base.support_floor(old, next, h);
                assert!((h - floor).abs() < 0.2, "Rampenkante zu hoch");
                h = floor;
                old = next;
                if step == n {
                    assert_eq!(h, 0.);
                }
            }
            assert!(h > 2.7, "Rückkehr auf Deck fehlgeschlagen");
        }
        let center = dir(&base, 0., base.spec.deck_height_m, 0.);
        let deck = base.support_floor(center, center, 3.8);
        let roof = base.support_floor(center, center, 7.0);
        assert!(roof > 5.4 && deck > 2.7 && deck < 2.9);
        let ceiling = base.headroom_limit(center, deck, 1.85).unwrap();
        assert!((ceiling - deck - (base.spec.hangar_clear_height_m - 1.85)).abs() < 0.03);
        // Von der Deckmitte kann man in den Hangar laufen, aber nicht
        // durch das Seitengeländer oder die massive Werkbank hindurch.
        let edge = dir(&base, base.deck_half_width() + 0.8, deck, 0.);
        assert!(base.blocks_horizontal(center, edge, deck, 1.85));
        let bench = base.workbench_center();
        let work = dir(&base, bench.x, deck, bench.y);
        assert!(base.blocks_horizontal(center, work, deck, 1.85));
        let bench_top = base.support_floor(work, work, 4.2);
        assert!(bench_top > 3.9 && bench_top < 4.2);
        let post = base.post_centers()[0];
        let toward = dir(&base, post.x, deck, post.y);
        assert!(base.blocks_horizontal(center, toward, deck, 1.85));
    }
    #[test]
    fn technische_kleinstwelt_ohne_station_bleibt_auf_boden() {
        let grid = PlanetGrid::new(4.0, 13.);
        let base = HomeBase::find(&grid, &Default::default(), &[]).unwrap();
        assert!(base.initialized && !base.enabled);
        let mut players = Players::default();
        let old = super::super::round::spawn_pose(&grid, PlayerId::HOST);
        players.join(PlayerId::HOST, old);
        let p = players.get_mut(PlayerId::HOST).unwrap();
        base.reset_player(p);
        assert_eq!(p.pose.pos, old.pos);
        assert_eq!(
            base.support_floor(old.pos.normalize(), old.pos.normalize(), 0.),
            0.
        );
    }
}
