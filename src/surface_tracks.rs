//! E191 production integration of E178's one bounded local ring/batch.
//! Confirmed movement and the existing E97/E109 snow/support authority are
//! read-only. Neither marks nor cursor history participate in physics, saves,
//! receipts, replication, material layers or economy.
use crate::{
    balancing::strata::MaterialId,
    game::home_base::HomeBase,
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        patch::CELL_M,
        volume_round::VolumeRound,
        volume_view::{VolumeFieldVisible, review_volume_surface_ready},
    },
    player::controller::ControllerSet,
    session::{
        GameState, Players, SnapshotEpoch,
        types::{HexId, PlayerId, VehicleId},
    },
    studio::tracks::{self, Contact, MarkStyle, PoolStats, TrackCursor, TrackPool},
    vehicles::{
        drive::DriveCameraSet,
        fleet::{Fleet, tangent},
        terrain_contact::{VolumeContact, confirmed_treads},
    },
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin},
};
use bevy::{camera::visibility::NoFrustumCulling, light::NotShadowCaster, math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};

mod review;

const CAPACITY: usize = 384;
const DRAW_M: f64 = 120.;
const EMIT_M: f64 = 65.;
const MAX_VEHICLES: usize = 4;
const MAX_FIELDS: usize = 128;
const TREAD_SPACING: f32 = 0.265;
const SEGMENT_M: f32 = 1.5;
const TOP_TOLERANCE: f32 = 0.028;
type PaidVersion = ([u128; MaterialId::ALL.len()], bool);

#[derive(Clone, Copy)]
struct WalkerSeen {
    seq: u32,
    jump: u32,
    land: u32,
    pos: DVec3,
    grounded: bool,
}
#[derive(Clone, Copy)]
struct CarSeen {
    pos: DVec3,
    forward: DVec3,
    flying: bool,
}
struct TreadSeen {
    cursor: TrackCursor,
    last: Contact,
}
#[derive(Resource)]
struct SurfaceTracks {
    pool: TrackPool,
    epoch: Option<u64>,
    anchor: DVec3,
    last_eye: Option<DVec3>,
    feet: BTreeMap<PlayerId, WalkerSeen>,
    cars: BTreeMap<VehicleId, CarSeen>,
    wheels: BTreeMap<(VehicleId, usize), TreadSeen>,
    paid: BTreeMap<HexId, PaidVersion>,
    last_receipt: Option<u64>,
    loaded: BTreeSet<HexId>,
    foot_marks: u64,
    tire_marks: u64,
    uploaded: Option<u64>,
}
impl Default for SurfaceTracks {
    fn default() -> Self {
        Self {
            pool: TrackPool::new(CAPACITY).expect("fixed track presentation budget"),
            epoch: None,
            anchor: DVec3::ZERO,
            last_eye: None,
            feet: BTreeMap::new(),
            cars: BTreeMap::new(),
            wheels: BTreeMap::new(),
            paid: BTreeMap::new(),
            last_receipt: None,
            loaded: BTreeSet::new(),
            foot_marks: 0,
            tire_marks: 0,
            uploaded: None,
        }
    }
}
#[derive(Resource, Default, Debug)]
pub struct SurfaceTrackStats {
    pub pool: PoolStats,
    pub foot_marks: u64,
    pub tire_marks: u64,
}
#[derive(Resource)]
struct Batch {
    entity: Entity,
    mesh: Handle<Mesh>,
}

/// The field's existing absolute cumulative E101 paid-material record provides
/// a cheap conservative invalidation token on host *and* replicated guest.
/// No renderer/network dirty queue is consumed, no new depth mask. A single
/// tiny changed cell invalidates every mark touching that field, deliberately
/// preferring disappearing decoration to a floating retained impression.
fn version(volume: &VolumeRound, hex: HexId) -> PaidVersion {
    volume
        .accounting
        .fields()
        .get(&hex)
        .map_or(([0; MaterialId::ALL.len()], false), |p| {
            (p.paid_mm_cells, p.completed)
        })
}
fn invalidate(state: &mut SurfaceTracks, volume: &VolumeRound, loaded: &BTreeSet<HexId>) {
    let seq = volume.accounting.last_seq();
    if seq != state.last_receipt {
        let dirty = state
            .paid
            .iter_mut()
            .filter_map(|(&h, v)| {
                let new = version(volume, h);
                let changed = *v != new;
                *v = new;
                changed.then_some(h)
            })
            .collect::<BTreeSet<_>>();
        if !dirty.is_empty() {
            state
                .pool
                .retain(|c| !dirty.contains(&HexId(c.surface as u32)));
            state
                .wheels
                .retain(|_, w| !dirty.contains(&HexId(w.last.surface as u32)));
        }
        state.last_receipt = seq;
    }
    if &state.loaded != loaded {
        state
            .pool
            .retain(|c| loaded.contains(&HexId(c.surface as u32)));
        state
            .wheels
            .retain(|_, w| loaded.contains(&HexId(w.last.surface as u32)));
        state.paid.retain(|h, _| loaded.contains(h));
        state.loaded = loaded.clone();
    }
}

struct Snow<'a> {
    grid: &'a PlanetGrid,
    volume: &'a VolumeRound,
    home: &'a HomeBase,
    loaded: &'a BTreeSet<HexId>,
    anchor: DVec3,
}
impl Snow<'_> {
    /// Existing quantized exposed material AND actual relief+column top.
    /// No radius reference fallback, no inferred snow on cleared bed or water.
    fn top(&self, point: DVec3) -> Option<(DVec3, HexId)> {
        let d = point.try_normalize()?;
        let h = self.grid.hex_at(d);
        if !self.loaded.contains(&h) {
            return None;
        }
        let col = self
            .volume
            .excavation
            .sample_at(
                self.grid,
                &self.volume.strata.baseline(self.grid, &self.volume.relief),
                d,
            )
            .ok()?;
        if col.exposed() != Some(MaterialId::Snow) {
            return None;
        }
        let radius = self.volume.relief.ground_radius(d)? + col.remaining_m();
        let p = d * radius;
        if self.home.reserves_surface(p, 0.03) {
            return None;
        }
        Some((p, col.key.hex))
    }
    /// True local snow normal from the real *outer* surface, not bare-bed
    /// normal alone. Reject adjacent different material/large discontinuity.
    fn center(&self, point: DVec3, gap: f64) -> Option<Contact> {
        let (p, h) = self.top(point)?;
        if p.distance(point) > gap {
            return None;
        }
        let d = p.normalize();
        let a = d.any_orthonormal_vector();
        let b = d.cross(a).normalize();
        let (left, _) = self.top(p - a * 0.045)?;
        let (right, _) = self.top(p + a * 0.045)?;
        let (back, _) = self.top(p - b * 0.045)?;
        let (front, _) = self.top(p + b * 0.045)?;
        if [left, right, back, front]
            .iter()
            .any(|q| (q.length() - p.length()).abs() > 0.05)
        {
            return None;
        }
        let mut n = (right - left).cross(front - back).try_normalize()?;
        if n.dot(d) < 0. {
            n = -n;
        }
        if n.dot(d) < 0.6 {
            return None;
        }
        Some(Contact {
            position: (p - self.anchor).as_vec3(),
            normal: n.as_vec3(),
            surface: u64::from(h.0),
        })
    }
    /// For every actual Studio imprint vertex, center and coverage probe,
    /// reproject onto the exact snow query. Tiny curved tread patches use
    /// the measured center normal; strict 2.8cm rejection avoids bridging
    /// walls/holes. Full interval tested separately at half gameplay cell.
    fn project(&self, p: Vec3, n: Vec3) -> Option<Contact> {
        let (top, h) = self.top(self.anchor + p.as_dvec3())?;
        let local = (top - self.anchor).as_vec3();
        if local.distance(p) > TOP_TOLERANCE {
            return None;
        }
        Some(Contact {
            position: local,
            normal: n.try_normalize()?,
            surface: u64::from(h.0),
        })
    }
    fn continuous(&self, a: Contact, b: Contact) -> bool {
        let distance = a.position.distance(b.position);
        if !(distance.is_finite() && distance > 0. && distance <= SEGMENT_M) {
            return false;
        }
        let n = (f64::from(distance) / (CELL_M * 0.49)).ceil() as usize;
        // Bounded half-cell tests, not just endpoint contact.
        if n > 128 {
            return false;
        }
        (0..=n.max(1)).all(|i| {
            let t = i as f32 / n.max(1) as f32;
            self.project(a.position.lerp(b.position, t), a.normal.lerp(b.normal, t))
                .is_some()
        })
    }
}
fn stamp(
    pool: &mut TrackPool,
    ground: &Snow,
    point: Contact,
    heading: Vec3,
    style: MarkStyle,
    fields: &mut BTreeSet<HexId>,
) -> bool {
    fields.insert(HexId(point.surface as u32));
    pool.stamp(point, heading, style, &mut |p, n| {
        let c = ground.project(p, n)?;
        fields.insert(HexId(c.surface as u32));
        Some(c)
    })
}
fn footprints(
    state: &mut SurfaceTracks,
    ground: &Snow,
    players: &Players,
    eye: DVec3,
    fields: &mut BTreeSet<HexId>,
) {
    let mut present = BTreeSet::new();
    for p in &players.0 {
        if !p.connected || p.pose.pos.distance(eye) > EMIT_M {
            continue;
        }
        present.insert(p.id);
        let now = WalkerSeen {
            seq: p.motion.step_seq,
            jump: p.motion.jump_seq,
            land: p.motion.land_seq,
            pos: p.pose.pos,
            grounded: p.motion.grounded && p.vehicle.is_none(),
        };
        let old = state.feet.insert(p.id, now);
        // A confirmed step_seq increment is the contact event; no render-time
        // gait clock. Coalesced/skipped steps are not reconstructed as fake
        // positions. Alternating footprint side is authored presentation.
        let Some(old) = old else {
            continue;
        };
        if !now.grounded
            || !old.grounded
            || now.jump != old.jump
            || now.land != old.land
            || now.seq.wrapping_sub(old.seq) != 1
            || now.pos.distance(old.pos) > 1.5
            || now.pos.distance(old.pos) < 0.001
        {
            continue;
        }
        let up = p.pose.pos.normalize_or(DVec3::Y);
        let heading = tangent(p.motion.velocity.try_normalize().unwrap_or(p.pose.look), up);
        let right = heading.cross(up);
        let left = now.seq % 2 != 0;
        let foot = p.pose.pos + right * if left { -0.09 } else { 0.09 };
        // Current authoritative actual snow beneath the foot; abstain under
        // station platform, in water, unready terrain or after landing/jump.
        let Some(c) = ground.center(foot, 0.055) else {
            continue;
        };
        if stamp(
            &mut state.pool,
            ground,
            c,
            heading.as_vec3(),
            MarkStyle::boot(left),
            fields,
        ) {
            state.foot_marks += 1;
        }
    }
    state.feet.retain(|id, _| present.contains(id));
}
fn tyres(
    state: &mut SurfaceTracks,
    ground: &Snow,
    fleet: &Fleet,
    eye: DVec3,
    fields: &mut BTreeSet<HexId>,
) {
    let contact = VolumeContact {
        grid: ground.grid,
        volume: ground.volume,
    };
    let mut cars = fleet
        .all
        .values()
        .filter(|v| v.pos.distance(eye) < EMIT_M)
        .collect::<Vec<_>>();
    cars.sort_by(|a, b| {
        a.pos
            .distance_squared(eye)
            .total_cmp(&b.pos.distance_squared(eye))
            .then(a.id.cmp(&b.id))
    });
    let mut present = BTreeSet::new();
    for v in cars.into_iter().take(MAX_VEHICLES) {
        present.insert(v.id);
        let now = CarSeen {
            pos: v.pos,
            forward: v.forward,
            flying: v.flying,
        };
        let old = state.cars.insert(v.id, now);
        if v.flying || v.driver.is_none() {
            state.wheels.retain(|(id, _), _| *id != v.id);
            continue;
        }
        // Each authoritative pose is observed once, never a new mark per
        // render frame or a new trail from stationary/settling cars.
        if old.is_some_and(|o| {
            o.pos.distance(now.pos) < 1e-7
                && o.forward.distance(now.forward) < 1e-7
                && o.flying == now.flying
        }) {
            continue;
        }
        if v.pos.normalize().distance(v.last_pos.normalize()) * ground.grid.radius() < 0.001 {
            state.wheels.retain(|(id, _), _| *id != v.id);
            continue;
        }
        let consecutive = old.is_some_and(|o| !o.flying && o.pos.distance(v.last_pos) < 0.001);
        let treads = confirmed_treads(&contact, v);
        let mut real = BTreeSet::new();
        for tread in treads {
            let Some(point) = ground.center(tread.position, 0.04) else {
                continue;
            };
            if point.normal.dot(tread.normal.as_vec3()) < 0.6 {
                continue;
            }
            real.insert(tread.index);
            fields.insert(HexId(point.surface as u32));
            let key = (v.id, tread.index);
            let mut work = state.wheels.remove(&key).unwrap_or_else(|| TreadSeen {
                cursor: TrackCursor::new(TREAD_SPACING, SEGMENT_M)
                    .expect("fixed tyre presentation spacing"),
                last: point,
            });
            let continuous = consecutive && ground.continuous(work.last, point);
            let count = work.cursor.advance(
                Some(point),
                tread.heading.as_vec3(),
                continuous,
                MarkStyle::tire(tread.width_m),
                &mut state.pool,
                &mut |p, n| {
                    let c = ground.project(p, n)?;
                    fields.insert(HexId(c.surface as u32));
                    Some(c)
                },
            );
            state.tire_marks = state.tire_marks.saturating_add(count as u64);
            work.last = point;
            state.wheels.insert(key, work);
        }
        state
            .wheels
            .retain(|(id, w), _| *id != v.id || real.contains(w));
    }
    state.cars.retain(|id, _| present.contains(id));
    state.wheels.retain(|(id, _), _| present.contains(id));
}

pub struct SurfaceTrackPlugin;
impl Plugin for SurfaceTrackPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SurfaceTracks>()
            .init_resource::<SurfaceTrackStats>()
            .add_systems(Startup, setup)
            .add_systems(Update, update.after(ControllerSet).after(DriveCameraSet));
        review::install(app);
    }
}
fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let mesh = meshes.add(TrackPool::new(1).unwrap().mesh());
    let entity = commands
        .spawn((
            Name::new("E191 local bounded snow tracks"),
            Mesh3d(mesh.clone()),
            MeshMaterial3d(mats.add(tracks::material())),
            AbsolutePosition(DVec3::ZERO),
            Transform::default(),
            Visibility::Hidden,
            NoFrustumCulling,
            NotShadowCaster,
        ))
        .id();
    commands.insert_resource(Batch { entity, mesh });
}
fn upload(world: &mut World, state: &mut SurfaceTracks) {
    let (entity, mesh) = {
        let b = world.resource::<Batch>();
        (b.entity, b.mesh.clone())
    };
    let stats = state.pool.stats();
    let active = stats.active > 0;
    if state.uploaded != Some(state.pool.revision()) {
        if let Some(mut asset) = world.resource_mut::<Assets<Mesh>>().get_mut(&mesh) {
            *asset = state.pool.mesh();
        }
        state.uploaded = Some(state.pool.revision());
    }
    if let Some(mut p) = world.get_mut::<AbsolutePosition>(entity) {
        if p.0 != state.anchor {
            p.0 = state.anchor;
        }
    }
    if let Some(mut vis) = world.get_mut::<Visibility>(entity) {
        let wanted = if active {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        if *vis != wanted {
            *vis = wanted;
        }
    }
    *world.resource_mut::<SurfaceTrackStats>() = SurfaceTrackStats {
        pool: stats,
        foot_marks: state.foot_marks,
        tire_marks: state.tire_marks,
    };
}
fn update(world: &mut World) {
    if !world.contains_resource::<Batch>() {
        return;
    }
    let playing = world
        .get_resource::<State<GameState>>()
        .is_some_and(|s| *s.get() == GameState::Playing);
    let epoch = world.get_resource::<SnapshotEpoch>().map(|e| e.0);
    if !playing
        || world
            .get_resource::<IceWorld>()
            .and_then(IceWorld::volume)
            .is_none()
    {
        world.resource_scope(|w, mut s: Mut<SurfaceTracks>| {
            if s.epoch.is_some() {
                *s = default();
                upload(w, &mut s);
            }
        });
        return;
    }
    let mut camera = world.query_filtered::<&Transform, With<MainCamera>>();
    let Ok(cam) = camera.single(world) else {
        return;
    };
    let eye = world.resource::<WorldOrigin>().absolute(cam.translation);
    if !eye.is_finite() {
        return;
    }
    let visible = {
        let mut q = world.query::<(&VolumeFieldVisible, &Visibility)>();
        q.iter(world)
            .filter(|(_, vis)| **vis != Visibility::Hidden)
            .map(|(f, _)| f.hex)
            .collect::<Vec<_>>()
    };
    let grid = world.resource::<PlanetGrid>();
    let loaded = visible
        .into_iter()
        .filter(|h| {
            grid.center(*h).distance(eye.normalize_or(DVec3::Y)) * grid.radius() < DRAW_M + 180.
                && review_volume_surface_ready(world, *h)
        })
        .collect::<BTreeSet<_>>();
    world.resource_scope(|world, mut s: Mut<SurfaceTracks>| {
        if s.epoch != epoch {
            *s = default();
            s.epoch = epoch;
            s.anchor = eye;
        }
        if eye.distance(s.anchor) > 80. {
            let delta = (s.anchor - eye).as_vec3();
            if s.pool.rebase(delta).is_err() {
                *s = default();
                s.epoch = epoch;
            } else {
                s.wheels.retain(|_, w| {
                    w.last.position += delta;
                    w.cursor.rebase(delta).is_ok()
                });
            }
            s.anchor = eye;
        }
        if s.last_eye.is_none_or(|old| old.distance(eye) > 20.) {
            let relative = (eye - s.anchor).as_vec3();
            s.pool
                .retain(|c| c.position.distance(relative) < DRAW_M as f32);
            s.last_eye = Some(eye);
        }
        let volume = world.resource::<IceWorld>().volume().unwrap();
        invalidate(&mut s, volume, &loaded);
        let ground = Snow {
            grid: world.resource::<PlanetGrid>(),
            volume,
            home: world.resource::<HomeBase>(),
            loaded: &loaded,
            anchor: s.anchor,
        };
        let mut fields = BTreeSet::new();
        footprints(
            &mut s,
            &ground,
            world.resource::<Players>(),
            eye,
            &mut fields,
        );
        tyres(&mut s, &ground, world.resource::<Fleet>(), eye, &mut fields);
        for h in fields {
            s.paid.entry(h).or_insert_with(|| version(volume, h));
        }
        // Normally only a handful of nearby real fields. Restart the purely
        // local bounded pool on an implausibly wide streaming selection.
        if s.paid.len() > MAX_FIELDS {
            *s = default();
            s.epoch = epoch;
            s.anchor = eye;
        }
        upload(world, &mut s);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{
            Balancing,
            strata::{ToolFamily, WorldSeed},
        },
        economy::ledger::Ledger,
        planet::{excavation::VolumeHit, volume_round::VolumeRound},
        session::types::{Cause, HitShape, SurfaceHit},
        tools::thermal::ThermalHit,
    };
    #[test]
    fn actual_snow_mark_discarded_on_authoritative_field_melt_and_no_mass_from_mark() {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut volume = VolumeRound::new(profile, &grid, &home).unwrap();
        let loaded = grid.ids().collect::<BTreeSet<_>>();
        let (dir, contact, anchor) = {
            let g = Snow {
                grid: &grid,
                volume: &volume,
                home: &home,
                loaded: &loaded,
                anchor: DVec3::ZERO,
            };
            let dir = grid
                .ids()
                .map(|h| grid.center(h))
                .find(|&d| {
                    let p = d * volume.outer_radius(&grid, d).unwrap();
                    g.center(p, 0.03).is_some()
                })
                .expect("real seeded snow support");
            let anchor = dir * volume.outer_radius(&grid, dir).unwrap();
            let g = Snow { anchor, ..g };
            (dir, g.center(anchor, 0.03).unwrap(), anchor)
        };
        let mut state = SurfaceTracks::default();
        state.anchor = anchor;
        state.loaded = loaded.clone();
        let mut ledger = Ledger::default();
        let before = volume.removed_m3();
        let mut touched = BTreeSet::new();
        let g = Snow {
            grid: &grid,
            volume: &volume,
            home: &home,
            loaded: &loaded,
            anchor,
        };
        let f = dir.any_orthonormal_vector().as_vec3();
        assert!(stamp(
            &mut state.pool,
            &g,
            contact,
            f,
            MarkStyle::boot(true),
            &mut touched
        ));
        for h in touched {
            state.paid.insert(h, version(&volume, h));
        }
        assert_eq!(volume.removed_m3(), before);
        assert_eq!(ledger.earned, 0.);
        let thermal = ThermalHit {
            family: ToolFamily::ALL
                .into_iter()
                .find(|&f| volume.profile.material(MaterialId::Snow).efficiency(f) > 0.)
                .unwrap(),
            energy_uj: 100_000_000_000,
        };
        let hit = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Dev,
                shape: HitShape::Disc {
                    center: dir,
                    radius_m: 0.3,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            },
            thermal,
        };
        volume.process(&grid, &values, &mut ledger, &[hit]).unwrap();
        assert!(volume.removed_m3() > before);
        invalidate(&mut state, &volume, &loaded);
        assert_eq!(state.pool.stats().active, 0);
    }
}
