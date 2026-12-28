//! Explicit local E234 Sandbox-only playable blockhouse preview from Claude E240.
//! No production/coop readiness is implied. Retains the old E81 deck, ramp,
//! rail and ceiling support; imported building walls/furniture become additive
//! real collision, and doors remain in the authored, verified open pose.
use crate::{
    game::home_base::{HomeBase, StationCollision, StationShape},
    models::base_workshop::LocalBounds,
    session::{
        GameState, Players, Role, SimSet,
        mode::{ModeRecord, WorldMode},
    },
    test_world::{Context, Mode},
    world_origin::{AbsolutePosition, WorldOrigin, render_translation},
};
use bevy::{
    camera::visibility::VisibilitySystems,
    gltf::GltfAssetLabel,
    math::DVec3,
    prelude::*,
    transform::TransformSystems,
    world_serialization::{WorldAsset, WorldAssetRoot, WorldInstanceReady},
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

const PATH: &str = "models/home_base/homebase.glb";
const COLLIDER_PREFIX: &str = "COZY_BLOCKHOUSE/";
const LEGACY_NAME: &str = "Homebase / Hangar";
const RAW: &str = include_str!("../assets/claude_blockhouse/kollision.json");

pub struct CozyBlockhousePlugin;
impl Plugin for CozyBlockhousePlugin {
    fn build(&self, app: &mut App) {
        let allowed = app.world().get_resource::<Context>().is_some_and(|c| {
            c.mode() == Mode::Sandbox && c.root().is_some() && c.data_root().is_some()
        });
        if !allowed || std::env::var("EISPLANET_COZY_PLAY").as_deref() != Ok("1") {
            return;
        }
        let parsed = match Contract::parse() {
            Ok(contract) => contract,
            Err(err) => {
                warn!("COZY_BLOCKHOUSE_CONTRACT_REJECTED {err}");
                return;
            }
        };
        app.insert_resource(Blockhouse {
            contract: parsed,
            ..default()
        })
        .add_observer(instance_ready)
        .add_systems(FixedUpdate, reapply_collision.after(SimSet::Output))
        .add_systems(
            PostUpdate,
            maintain
                .before(TransformSystems::Propagate)
                .before(VisibilitySystems::VisibilityPropagate),
        );
    }
}

#[derive(Deserialize, Clone, Debug)]
struct BoxContract {
    min: [f64; 3],
    max: [f64; 3],
}
#[derive(Deserialize, Clone, Debug)]
struct Cylinder {
    mitte: [f64; 2],
    radius: f64,
    y: [f64; 2],
}
#[derive(Deserialize, Clone, Debug)]
struct Door {
    knoten: String,
    gelenk: [f64; 3],
    achse: [f64; 3],
    winkel_offen: f64,
    versatz_offen: [f64; 3],
    blatt_lokal: BoxContract,
    schwenk_frei: bool,
}
#[derive(Deserialize, Clone, Debug)]
struct Ramp {
    oben: [f64; 3],
    unten: [f64; 3],
    breite: f64,
}
#[derive(Deserialize, Clone, Debug)]
struct House {
    kaesten: BTreeMap<String, BoxContract>,
    zylinder: BTreeMap<String, Cylinder>,
    rampe: Ramp,
    tueren: BTreeMap<String, Door>,
    wege: BTreeMap<String, bool>,
    startplaetze_frei: BTreeMap<String, bool>,
}
#[derive(Deserialize, Clone, Debug)]
struct Contract {
    homebase: House,
    spielerradius: f64,
}
impl Default for Contract {
    fn default() -> Self {
        Self::parse().expect("already validated blockhouse contract")
    }
}
impl Contract {
    fn parse() -> Result<Self, String> {
        let data: Self = serde_json::from_str(RAW).map_err(|e| e.to_string())?;
        let h = &data.homebase;
        if (data.spielerradius - 0.35).abs() > 0.0001
            || h.kaesten.len() != 39
            || h.zylinder.len() != 10
            || h.tueren.len() != 7
            || !h.wege.values().all(|v| *v)
            || !["(-1.2, 2)", "(1.2, 2)", "(0, 2)"]
                .iter()
                .all(|k| h.startplaetze_frei.get(*k) == Some(&true))
            || h.rampe.oben != [0., 2.8, -7.]
            || h.rampe.unten != [0., -0.1, -17.]
            || h.rampe.breite != 4.
        {
            return Err("unexpected contract geometry or route proof".into());
        }
        if !h.tueren.iter().all(|(name, d)| {
            name == &d.knoten
                && d.schwenk_frei
                && d.achse == [0., 1., 0.]
                && d.winkel_offen.is_finite()
                && DVec3::from_array(d.gelenk).is_finite()
                && DVec3::from_array(d.versatz_offen).is_finite()
        }) {
            return Err("invalid open door contract".into());
        }
        data.shapes()?;
        Ok(data)
    }
    fn shapes(&self) -> Result<Vec<StationShape>, String> {
        let h = &self.homebase;
        let mut out = Vec::new();
        for (name, b) in &h.kaesten {
            let min = DVec3::from_array(b.min);
            let max = DVec3::from_array(b.max);
            // Low authored plinth is a climbable slab, not an impassable wall.
            let wall = name == "Boden" || max.y - min.y > 0.35;
            push(&mut out, name, min, max, wall)?;
        }
        // Conservative narrow x strips cover each round furniture footprint;
        // unlike one big AABB they preserve the walkable corners around it.
        for (name, c) in &h.zylinder {
            if !c.radius.is_finite() || c.radius <= 0. || !c.mitte.iter().all(|v| v.is_finite()) {
                return Err(format!("bad cylinder {name}"));
            }
            let cuts = ((2. * c.radius / 0.15).ceil() as usize).clamp(2, 32);
            let [cx, cz] = c.mitte;
            for i in 0..cuts {
                let a = -c.radius + 2. * c.radius * i as f64 / cuts as f64;
                let b = -c.radius + 2. * c.radius * (i + 1) as f64 / cuts as f64;
                let closest = if a <= 0. && b >= 0. {
                    0.
                } else {
                    a.abs().min(b.abs())
                };
                let z = (c.radius * c.radius - closest * closest).max(0.).sqrt();
                push(
                    &mut out,
                    &format!("{name}/{i}"),
                    DVec3::new(cx + a, c.y[0], cz - z),
                    DVec3::new(cx + b, c.y[1], cz + z),
                    true,
                )?;
            }
        }
        // Open leaves are also solid. Split local width into small cells, then
        // rotate the corners to tight conservative AABBs (not a whole door arc).
        for (name, d) in &h.tueren {
            let a = DVec3::from_array(d.blatt_lokal.min);
            let b = DVec3::from_array(d.blatt_lokal.max);
            if !(b - a).cmpgt(DVec3::ZERO).all() {
                return Err(format!("bad door {name}"));
            }
            let cut = ((b.x - a.x) / 0.12).ceil() as usize;
            if cut == 0 || cut > 32 {
                return Err(format!("invalid door width {name}"));
            }
            let origin = DVec3::from_array(d.gelenk) + DVec3::from_array(d.versatz_offen);
            let (s, c) = d.winkel_offen.to_radians().sin_cos();
            for i in 0..cut {
                let x0 = a.x + (b.x - a.x) * i as f64 / cut as f64;
                let x1 = a.x + (b.x - a.x) * (i + 1) as f64 / cut as f64;
                let mut min = DVec3::splat(f64::INFINITY);
                let mut max = DVec3::splat(f64::NEG_INFINITY);
                for x in [x0, x1] {
                    for y in [a.y, b.y] {
                        for z in [a.z, b.z] {
                            let p = origin + DVec3::new(c * x + s * z, y, -s * x + c * z);
                            min = min.min(p);
                            max = max.max(p);
                        }
                    }
                }
                push(&mut out, &format!("Door/{name}/{i}"), min, max, true)?;
            }
        }
        Ok(out)
    }
}
fn push(
    out: &mut Vec<StationShape>,
    name: &str,
    min: DVec3,
    max: DVec3,
    wall: bool,
) -> Result<(), String> {
    if !min.is_finite()
        || !max.is_finite()
        || !(max - min).cmpgt(DVec3::ZERO).all()
        || min.abs().max_element() > 30.
        || max.abs().max_element() > 30.
    {
        return Err(format!("bad bounds for {name}"));
    }
    out.push(StationShape {
        collider: format!("{COLLIDER_PREFIX}{name}"),
        bounds: LocalBounds { min, max },
        ramp: None,
        wall,
    });
    Ok(())
}

#[derive(Component)]
struct NativeHouse;
#[derive(Resource, Default)]
struct Blockhouse {
    contract: Contract,
    root: Option<Entity>,
    ready: bool,
    active: bool,
    rejected: bool,
    mesh_count: usize,
    collision: Vec<StationShape>,
    hidden: BTreeMap<Entity, Visibility>,
}
fn permitted(world: &World) -> bool {
    world
        .get_resource::<State<GameState>>()
        .is_some_and(|s| *s.get() == GameState::Playing)
        && world.get_resource::<Role>() == Some(&Role::Solo)
        && world
            .get_resource::<ModeRecord>()
            .is_some_and(|m| m.mode() == WorldMode::Sandbox)
        && world.get_resource::<Context>().is_some_and(|c| {
            c.mode() == Mode::Sandbox && c.root().is_some() && c.data_root().is_some()
        })
}
fn supported(base: &HomeBase) -> bool {
    let s = &base.spec;
    base.initialized
        && base.enabled
        && [
            s.deck_width_m - 12.,
            s.deck_length_m - 14.,
            s.deck_height_m - 2.8,
            s.ramp_width_m - 4.,
            s.ramp_length_m - 10.,
            s.collision_radius_m - 0.35,
            base.ramp_toe_y() + 0.1,
        ]
        .iter()
        .all(|d| d.abs() < 0.05)
}
fn instance_ready(
    ready: On<WorldInstanceReady>,
    roots: Query<(), With<NativeHouse>>,
    children: Query<&Children>,
    meshes: Query<(), (With<Mesh3d>, With<MeshMaterial3d<StandardMaterial>>)>,
    mut house: ResMut<Blockhouse>,
) {
    if house.root != Some(ready.entity) || roots.get(ready.entity).is_err() {
        return;
    }
    house.mesh_count = children
        .iter_descendants(ready.entity)
        .filter(|e| meshes.get(*e).is_ok())
        .count();
    house.ready = house.mesh_count > 0;
    if !house.ready {
        house.rejected = true;
        warn!("COZY_BLOCKHOUSE_EMPTY native scene left legacy active");
    }
}
fn descendants(world: &World, root: Entity) -> Vec<Entity> {
    let mut list = Vec::new();
    let mut stack = vec![root];
    while let Some(e) = stack.pop() {
        if let Some(children) = world.get::<Children>(e) {
            for child in children.iter() {
                list.push(child);
                stack.push(child);
            }
        }
    }
    list
}
fn set_open_doors(world: &mut World, house: &Blockhouse, root: Entity) -> Result<(), String> {
    let mut found = BTreeSet::new();
    for e in descendants(world, root) {
        let Some(name) = world.get::<Name>(e).map(|name| name.as_str().to_owned()) else {
            continue;
        };
        let Some(d) = house.contract.homebase.tueren.get(&name) else {
            continue;
        };
        if !found.insert(name.clone()) {
            return Err(format!("duplicate door {name}"));
        }
        let Some(mut t) = world.get_mut::<Transform>(e) else {
            return Err(format!("door transform absent {name}"));
        };
        let expected = Vec3::from_array(d.gelenk.map(|v| v as f32));
        if t.translation.distance(expected) > 0.015 {
            return Err(format!("door pivot mismatch {name}"));
        }
        t.translation = expected + Vec3::from_array(d.versatz_offen.map(|v| v as f32));
        t.rotation = Quat::from_rotation_y(d.winkel_offen.to_radians() as f32);
    }
    if found.len() != house.contract.homebase.tueren.len() {
        return Err(format!("found {} of 7 doors", found.len()));
    }
    Ok(())
}
fn combined(base: &HomeBase, shapes: &[StationShape]) -> StationCollision {
    let mut result = base.station_collision().clone();
    result
        .shapes
        .retain(|s| !s.collider.starts_with(COLLIDER_PREFIX));
    result.shapes.extend_from_slice(shapes);
    result
}
fn apply(world: &mut World, shapes: &[StationShape]) {
    if let Some(mut base) = world.get_resource_mut::<HomeBase>() {
        let new = combined(&base, shapes);
        if base.station_collision() != &new {
            base.set_station_collision(new);
        }
    }
}
fn reapply_collision(world: &mut World) {
    let Some(house) = world.get_resource::<Blockhouse>() else {
        return;
    };
    let shapes = if house.active && permitted(world) {
        house.collision.clone()
    } else {
        Vec::new()
    };
    // station_runtime::refresh in SimSet::Output regenerates module geometry;
    // re-append this local-only addition after it, preserving paid module data.
    apply(world, &shapes);
}
fn clear_current_players(world: &World, base: &HomeBase, shapes: &[StationShape]) -> bool {
    let Some(players) = world.get_resource::<Players>() else {
        return false;
    };
    players.0.iter().filter(|p| p.connected).all(|p| {
        let q = base.local(p.pose.pos);
        let c = base.spec.collision_radius_m;
        !shapes.iter().any(|s| {
            s.wall
                && q.x > s.bounds.min.x - c
                && q.x < s.bounds.max.x + c
                && q.z > s.bounds.min.z - c
                && q.z < s.bounds.max.z + c
                && q.y < s.bounds.max.y - 0.02
                && q.y + 1.9 > s.bounds.min.y + 0.03
        })
    })
}
fn route_ok(base: &HomeBase, shapes: &[StationShape]) -> bool {
    let mut b = base.clone();
    b.set_station_collision(combined(base, shapes));
    // Validate the actual E80/E83 movement implementation (including legacy
    // guards) on both default solo spawn sides and the main open portal/ramp.
    for side in [-1., 1.] {
        let pts = [
            (1.2 * side, 2.),
            (2.35 * side, 2.),
            (2.35 * side, -3.35),
            (0., -3.35),
            (0., -7.),
        ];
        for pair in pts.windows(2) {
            let a = b.point(DVec3::new(pair[0].0, 2.8, pair[0].1));
            let z = b.point(DVec3::new(pair[1].0, 2.8, pair[1].1));
            let steps = (a.distance(z) / 0.1).ceil() as usize;
            let mut last = a;
            for i in 1..=steps {
                let next = a.lerp(z, i as f64 / steps as f64);
                let feet = last.length() - b.radius_m;
                if b.blocks_horizontal(last.normalize(), next.normalize(), feet, 1.9) {
                    return false;
                }
                last = next;
            }
        }
    }
    true
}
fn hide_legacy(world: &mut World, house: &mut Blockhouse) {
    let roots: Vec<Entity> = {
        let mut q = world.query::<(Entity, &Name)>();
        q.iter(world)
            .filter_map(|(e, n)| (n.as_str() == LEGACY_NAME).then_some(e))
            .collect()
    };
    for root in roots {
        for e in descendants(world, root) {
            if world.get::<Mesh3d>(e).is_none() {
                continue;
            }
            if let Some(mut vis) = world.get_mut::<Visibility>(e) {
                house.hidden.entry(e).or_insert(*vis);
                *vis = Visibility::Hidden;
            }
        }
    }
}
fn teardown(world: &mut World, house: &mut Blockhouse) {
    if let Some(root) = house.root.take() {
        if let Ok(mut e) = world.get_entity_mut(root) {
            e.despawn();
        }
    }
    for (e, v) in std::mem::take(&mut house.hidden) {
        if let Some(mut vis) = world.get_mut::<Visibility>(e) {
            *vis = v;
        }
    }
    if house.active {
        apply(world, &[]);
    }
    house.active = false;
    house.ready = false;
    house.rejected = false;
    house.collision.clear();
    house.mesh_count = 0;
}
fn maintain(world: &mut World) {
    let Some(mut house) = world.remove_resource::<Blockhouse>() else {
        return;
    };
    maintain_inner(world, &mut house);
    world.insert_resource(house);
}
fn maintain_inner(world: &mut World, house: &mut Blockhouse) {
    if !permitted(world) {
        teardown(world, house);
        return;
    }
    let Some(base) = world.get_resource::<HomeBase>().cloned() else {
        return;
    };
    if !supported(&base) {
        teardown(world, house);
        return;
    }
    let Some(origin) = world.get_resource::<WorldOrigin>().map(|o| o.0) else {
        return;
    };
    if house.rejected {
        return;
    }
    if house.root.is_none() {
        let handle: Handle<WorldAsset> = world
            .resource::<AssetServer>()
            .load(GltfAssetLabel::Scene(0).from_asset(PATH));
        house.root = Some(
            world
                .spawn((
                    NativeHouse,
                    Name::new("Cozy native playable blockhouse"),
                    WorldAssetRoot(handle),
                    AbsolutePosition(base.origin()),
                    Transform::from_translation(render_translation(base.origin(), origin))
                        .with_rotation(base.rotation()),
                    Visibility::Hidden,
                ))
                .id(),
        );
        return;
    }
    let root = house.root.unwrap();
    if let Some(mut transform) = world.get_mut::<Transform>(root) {
        transform.translation = render_translation(base.origin(), origin);
        transform.rotation = base.rotation();
    }
    if let Some(mut absolute) = world.get_mut::<AbsolutePosition>(root) {
        absolute.0 = base.origin();
    }
    if !house.ready {
        return;
    }
    if !house.active {
        let Ok(shapes) = house.contract.shapes() else {
            house.rejected = true;
            return;
        };
        if !route_ok(&base, &shapes) {
            house.rejected = true;
            warn!("COZY_BLOCKHOUSE_ROUTE_REJECTED actual E80 route failed, retaining legacy base");
            return;
        }
        if !clear_current_players(world, &base, &shapes) {
            return;
        }
        if let Err(e) = set_open_doors(world, house, root) {
            house.rejected = true;
            warn!("COZY_BLOCKHOUSE_DOOR_REJECTED {e}; legacy retained");
            return;
        }
        // Never hide the working base until native PBR meshes, all door nodes,
        // actual collision route and current player clearance have passed.
        house.collision = shapes;
        house.active = true;
        apply(world, &house.collision);
        if let Some(mut v) = world.get_mut::<Visibility>(root) {
            *v = Visibility::Inherited;
        }
        info!(
            "COZY_BLOCKHOUSE_PLAYABLE_READY meshes={} colliders={} doors=open main_portal=verified isolated_solo=true legacy_ceiling_and_rails_retained=true",
            house.mesh_count,
            house.collision.len()
        );
    }
    apply(world, &house.collision);
    hide_legacy(world, house);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blockhouse_contract_and_routes() {
        let c = Contract::parse().unwrap();
        let shapes = c.shapes().unwrap();
        assert!(shapes.len() > 100);
        let grid = crate::planet::grid::PlanetGrid::new(2000., 20_000.);
        let base = HomeBase::preview(&grid, &Default::default());
        assert!(supported(&base));
        assert!(route_ok(&base, &shapes));
        assert_eq!(combined(&base, &shapes).shapes.len(), shapes.len());
    }
}
