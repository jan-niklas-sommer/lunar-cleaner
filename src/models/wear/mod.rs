//! E154: cosmetic, instance-local use and cold-surface appearance.
//!
//! No simulation state, controls, network, energy, thawing or collision is changed.
mod surface;
pub use surface::*;

use super::{
    animation::ToolMotion,
    bots::RobotModelId,
    early::{ToolModelSet, ToolMount},
    registry::{ModelFallback, ModelReady, ModelSlot, ModelTint},
    transport::VehicleModel,
};
use crate::{
    automation::robots::Robots,
    balancing::Balancing,
    heat_tools::{Flame, rendered_flame_active},
    session::{GameState, Players, RoundSetup, SnapshotEpoch, types::*},
    supply::{gas::GasFlow, placement::Buildings},
    tools::use_tool::ToolFrame,
    vehicles::fleet::Fleet,
};
use bevy::{
    camera::primitives::Aabb,
    gltf::{GltfMaterialName, GltfMeshName},
    mesh::MeshTag,
    pbr::MaterialPlugin,
    prelude::*,
    transform::TransformSystems,
};
use std::collections::{HashMap, HashSet};

/// Visual ownership of each separate placed pipe root. Do not copy the existing
/// BuildingVisualId onto segments: that ID also spawns instrument displays.
#[derive(Component, Clone, Copy, Debug)]
pub struct WearPipeOwner(pub BuildingId);

/// Explicit opt-in on the non-overlapping upper homebase roof batch.
#[derive(Component, Clone, Copy, Debug)]
pub struct WearStationRoof;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum WearOwner {
    Tool(Entity, PlayerId),
    Vehicle(VehicleId),
    Robot(RobotId),
    Pipe(BuildingId),
    Station,
}

/// Attached only to semantically authorized imported/real surfaces. It retains
/// the source material for audits and masks the state's exact channel subset.
#[derive(Component, Clone, Debug)]
pub struct WearBinding {
    pub owner: WearOwner,
    pub flags: u8,
    pub source: Handle<StandardMaterial>,
}

#[derive(Resource, Default)]
pub struct WearStates {
    epoch: Option<u64>,
    pub states: HashMap<WearOwner, WearState>,
}
impl WearStates {
    pub fn state(&self, owner: WearOwner) -> WearState {
        self.states
            .get(&owner)
            .copied()
            .unwrap_or_else(|| match owner {
                WearOwner::Vehicle(_) | WearOwner::Station => WearState::exterior_cold(),
                _ => WearState::default(),
            })
    }
}

#[derive(Resource, Default)]
struct Pending(HashSet<Entity>);
#[derive(Resource)]
pub struct WearEnabled(pub bool);
#[derive(Resource)]
pub struct WearArt {
    pub mask: Handle<Image>,
}

#[derive(SystemSet, Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub struct WearSet;

pub struct WearPlugin;
impl Plugin for WearPlugin {
    fn build(&self, app: &mut App) {
        // Local review/benchmark switch. The default game always uses wear.
        // OFF does not create even the packed wear image or replace a material.
        let wear = std::env::var("EISPLANET_WEAR").ok().as_deref() != Some("0");
        app.insert_resource(WearEnabled(wear))
            .init_resource::<WearStates>()
            .init_resource::<WearCache>()
            .init_resource::<Pending>()
            .add_plugins(MaterialPlugin::<WearMaterial>::default())
            .add_systems(Startup, prepare.run_if(enabled))
            .add_systems(RoundSetup, reset)
            .add_systems(OnExit(GameState::Playing), reset)
            .add_systems(OnEnter(GameState::Playing), seed_existing.run_if(enabled))
            .add_systems(OnEnter(GameState::Menu), seed_existing.run_if(enabled))
            .add_systems(
                PostUpdate,
                collect_candidates.before(WearSet).run_if(enabled),
            )
            .add_systems(
                PostUpdate,
                (
                    advance_states.run_if(in_state(GameState::Playing)),
                    bind_candidates,
                    publish_tags,
                )
                    .chain()
                    .in_set(WearSet)
                    .after(ToolModelSet)
                    .after(ToolFrame::View)
                    .before(TransformSystems::Propagate)
                    .run_if(enabled),
            );
    }
}
fn enabled(mode: Res<WearEnabled>) -> bool {
    mode.0
}
fn prepare(mut commands: Commands, mut images: ResMut<Assets<Image>>) {
    commands.insert_resource(WearArt {
        mask: images.add(build_mask(include_bytes!(
            "../../../assets/materials/trims/wear/wear-mask-mips.rgba8"
        ))),
    });
}
fn reset(mut state: ResMut<WearStates>) {
    *state = WearStates::default();
}

// The E226 exporter batches by joint and material. Mesh names are no longer
// surface classes. The shader projects its masks in local metres from position
// and normal, so this also works without texture coordinates or tangents.
fn e226_key(owner: SurfaceOwner<'_>, material: &str) -> Option<WearKey> {
    match (owner, material) {
        (SurfaceOwner::Vehicle, "Paint" | "Cream") => {
            Some(WearKey::new(WEAR | SHARED_DUST | FROST, 1.3, 0., 0.))
        }
        (SurfaceOwner::Tool("feuerstock"), "Iron") => Some(WearKey::new(WEAR, 5.5, 0., 0.)),
        (SurfaceOwner::Tool(key), "Paint" | "Cream") if !matches!(key, "atem" | "feuerstock") => {
            Some(WearKey::new(WEAR | SOOT, 5.5, 0., 0.))
        }
        _ => None,
    }
}

// A fresh GLTF material primitive exists for every new LOD import as well as
// the first ModelReady. Do not use Added<ModelReady> alone: LOD swaps retain it.
// Ordinary UI, fallback cubes, effects and unmarked extras never enter the queue.
fn is_candidate(
    material: Option<&GltfMaterialName>,
    mesh: Option<&GltfMeshName>,
    roof: Option<&WearStationRoof>,
    name: Option<&Name>,
) -> bool {
    roof.is_some() && name.is_some_and(|n| n.as_str() == "Hangar / RoofExterior")
        || material.is_some_and(|m| {
            matches!(m.0.as_str(), "Paint" | "Cream" | "Iron")
                || m.0.starts_with("Vehicle Exterior Paint ")
                || matches!(
                    m.0.as_str(),
                    "Vehicle Exterior Trim Grille"
                        | "Vehicle Exterior Trim Hem"
                        | "E154_CondensationOuter"
                )
                || (m.0 == "E154_HeatFinish"
                    && mesh.is_some_and(|n| {
                        n.0 == "FrontTrim" || n.0 == "ArtCap" || n.0.starts_with("ArtRail_")
                    }))
                || (m.0 == "steel" && mesh.is_some_and(|n| n.0 == "HeatGlyphTrim"))
                || (m.0 == "Iceworks / Frostline enamel + steel"
                    && mesh.is_some_and(|n| n.0 == "RetainingFerrule"))
                || m.0.starts_with("E154_SootExterior_")
        })
}
fn collect_candidates(
    mut pending: ResMut<Pending>,
    added: Query<
        (
            Entity,
            Option<&GltfMaterialName>,
            Option<&GltfMeshName>,
            Option<&WearStationRoof>,
            Option<&Name>,
        ),
        (
            With<Mesh3d>,
            With<MeshMaterial3d<StandardMaterial>>,
            Or<(
                Added<MeshMaterial3d<StandardMaterial>>,
                Added<GltfMaterialName>,
                Added<Name>,
            )>,
        ),
    >,
) {
    for (entity, material, mesh, roof, name) in &added {
        if is_candidate(material, mesh, roof, name) {
            pending.0.insert(entity);
        }
    }
}

/// The homebase is intentionally reused from main menu to Solo. Also reseed
/// existing primitives once on state entry, so RoundSetup or delayed imports
/// cannot lose a previously observed Added event. This is not a frame scan.
fn seed_existing(
    mut pending: ResMut<Pending>,
    existing: Query<
        (
            Entity,
            Option<&GltfMaterialName>,
            Option<&GltfMeshName>,
            Option<&WearStationRoof>,
            Option<&Name>,
        ),
        (With<Mesh3d>, With<MeshMaterial3d<StandardMaterial>>),
    >,
) {
    for (entity, material, mesh, roof, name) in &existing {
        if is_candidate(material, mesh, roof, name) {
            pending.0.insert(entity);
        }
    }
}
/// At most one visual state per actual owner; never one state/cache/material
/// per particle or primitive. A new ToolMount entity is a fresh cold tool.
fn advance_states(
    time: Res<Time>,
    snapshot: Res<SnapshotEpoch>,
    flames: Query<(&Flame, &Visibility)>,
    players: Res<Players>,
    mounts: Query<(Entity, &ToolMount)>,
    motion: Res<ToolMotion>,
    balancing: Res<Balancing>,
    fleet: Res<Fleet>,
    robots: Res<Robots>,
    buildings: Res<Buildings>,
    gas: Res<GasFlow>,
    mut state: ResMut<WearStates>,
    mut live: Local<HashSet<WearOwner>>,
) {
    if state.epoch != Some(snapshot.0) {
        state.states.clear();
        state.epoch = Some(snapshot.0);
    }
    let dt = time.delta_secs().min(0.2);
    live.clear();
    live.insert(WearOwner::Station);
    for (root, mount) in &mounts {
        let Some(p) = players.get(mount.player) else {
            continue;
        };
        if p.tool != mount.key || !p.connected || p.vehicle.is_some() {
            continue;
        }
        if matches!(mount.key.as_str(), "atem" | "feuerstock") {
            continue;
        }
        let owner = WearOwner::Tool(root, mount.player);
        live.insert(owner);
        // EXACT native signal: show_flames has already evaluated the current
        // depth-aware ray, physical footprint and visible geometry in ToolFrame::View.
        // Confirmed emitted projectiles use their existing motion event instead.
        let active = balancing.werkzeuge.get(&p.tool).is_some_and(|setting| {
            if setting.projektil.is_some() {
                motion.pose(p.id).shot_flash > 0.
            } else {
                rendered_flame_active(&flames, p.id)
            }
        });
        state.states.entry(owner).or_default().tool_step(active, dt);
    }
    for (&id, v) in &fleet.all {
        let owner = WearOwner::Vehicle(id);
        live.insert(owner);
        state
            .states
            .entry(owner)
            .or_insert_with(WearState::exterior_cold)
            .vehicle_step(v.speed.abs() > 0.05 || v.working, dt);
    }
    for (&id, r) in &robots.all {
        let owner = WearOwner::Robot(id);
        live.insert(owner);
        state
            .states
            .entry(owner)
            .or_default()
            .tool_step(r.working, dt);
    }
    for (&id, b) in &buildings.all {
        if !matches!(
            b.kind,
            BuildKind::Pipeline { .. } | BuildKind::Gasanschluss { .. }
        ) {
            continue;
        }
        let owner = WearOwner::Pipe(id);
        live.insert(owner);
        // GasFlow only lists actually traversed positively supplied paths.
        state
            .states
            .entry(owner)
            .or_default()
            .pipe_step(gas.0.contains(&id), dt);
    }
    state.states.retain(|owner, _| live.contains(owner));
}

#[derive(Debug)]
enum FoundOwner {
    Pending,
    Reject,
    Ready(WearOwner, Option<String>, &'static str),
}
type Ancestry<'w, 's> = Query<
    'w,
    's,
    (
        Option<&'static ChildOf>,
        Option<&'static ModelSlot>,
        Option<&'static ModelReady>,
        Option<&'static ModelTint>,
        Option<&'static ModelFallback>,
        Option<&'static ToolMount>,
        Option<&'static VehicleModel>,
        Option<&'static RobotModelId>,
        Option<&'static WearPipeOwner>,
        Option<&'static Visibility>,
    ),
>;
fn closest_owner(mut entity: Entity, parents: &Ancestry) -> FoundOwner {
    let mut hidden = false;
    for _ in 0..32 {
        let Ok((parent, slot, ready, tint, fallback, tool, vehicle, robot, pipe, vis)) =
            parents.get(entity)
        else {
            return FoundOwner::Reject;
        };
        if tint.is_some() || fallback.is_some() {
            return FoundOwner::Reject;
        }
        hidden |= vis.is_some_and(|v| *v == Visibility::Hidden);
        if let Some(slot) = slot {
            let known = if let Some(t) = tool {
                Some((WearOwner::Tool(entity, t.player), Some(t.key.clone())))
            } else if let Some(v) = vehicle {
                Some((WearOwner::Vehicle(v.0), None))
            } else if let Some(r) = robot {
                Some((WearOwner::Robot(r.0), None))
            } else if let Some(p) = pipe {
                Some((WearOwner::Pipe(p.0), None))
            } else {
                None
            };
            // In particular a driver's nested ModelSlot is not vehicle paint.
            return match known {
                None => FoundOwner::Reject,
                Some(_) if ready.is_none() || hidden => FoundOwner::Pending,
                Some((owner, key)) => FoundOwner::Ready(owner, key, slot.path),
            };
        }
        let Some(parent) = parent else {
            return FoundOwner::Reject;
        };
        entity = parent.parent();
    }
    FoundOwner::Reject
}
fn bind_candidates(
    mut commands: Commands,
    mut pending: ResMut<Pending>,
    candidates: Query<
        (
            &MeshMaterial3d<StandardMaterial>,
            Option<&GltfMaterialName>,
            Option<&GltfMeshName>,
            Option<&Name>,
            Option<&Aabb>,
            Option<&MeshTag>,
            Option<&WearBinding>,
            Option<&WearStationRoof>,
        ),
        With<Mesh3d>,
    >,
    ancestry: Ancestry,
    state: Res<WearStates>,
    art: Res<WearArt>,
    sources: Res<Assets<StandardMaterial>>,
    mut materials: ResMut<Assets<WearMaterial>>,
    mut cache: ResMut<WearCache>,
) {
    for entity in std::mem::take(&mut pending.0) {
        let Ok((source, material, mesh, name, bounds, tag, binding, roof)) = candidates.get(entity)
        else {
            continue;
        };
        // Do not write to any mesh already assigned another GPU tag.
        if tag.is_some() || binding.is_some() {
            continue;
        }
        let station = roof.is_some() && name.is_some_and(|n| n.as_str() == "Hangar / RoofExterior");
        let (owner, toolkey, path) = if station {
            (WearOwner::Station, None, "")
        } else {
            match closest_owner(entity, &ancestry) {
                FoundOwner::Pending => {
                    pending.0.insert(entity);
                    continue;
                }
                FoundOwner::Reject => continue,
                FoundOwner::Ready(owner, key, path) => (owner, key, path),
            }
        };
        let class = match owner {
            WearOwner::Tool(..) => SurfaceOwner::Tool(toolkey.as_deref().unwrap_or("")),
            WearOwner::Vehicle(_) => SurfaceOwner::Vehicle,
            WearOwner::Robot(_) => SurfaceOwner::Robot,
            WearOwner::Pipe(_) => SurfaceOwner::Pipe,
            WearOwner::Station => SurfaceOwner::Station,
        };
        let mat = material.map_or("", |m| m.0.as_str());
        let mesh = if station {
            "Hangar / RoofExterior"
        } else {
            mesh.map_or_else(|| name.map_or("", |n| n.as_str()), |m| m.0.as_str())
        };
        let (min, max) = bounds.map_or((Vec3::ZERO, Vec3::ZERO), |b| {
            (
                Vec3::from(b.center - b.half_extents),
                Vec3::from(b.center + b.half_extents),
            )
        });
        let key = if path.starts_with("models/e226/") {
            e226_key(class, mat)
        } else {
            choose_key(class, mat, mesh, min, max)
        };
        let Some(key) = key else {
            continue;
        };
        if key.flags() & HOT != 0 && bounds.is_none() {
            pending.0.insert(entity);
            continue;
        }
        if sources.get(&source.0).is_none() {
            pending.0.insert(entity);
            continue;
        }
        let Some(handle) = cache.get(&source.0, key, &sources, &mut materials, &art.mask) else {
            continue;
        };
        let flags = key.flags();
        commands
            .entity(entity)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((
                MeshMaterial3d(handle),
                MeshTag::with_type::<WearState>(state.state(owner).packed_for(flags)),
                WearBinding {
                    owner,
                    flags,
                    source: source.0.clone(),
                },
            ));
    }
}
fn publish_tags(
    state: Res<WearStates>,
    studio_heat: Option<Res<crate::studio::heat_fx::HeatFxState>>,
    mut bind: Query<(&WearBinding, &mut MeshTag)>,
) {
    for (binding, mut tag) in &mut bind {
        let baseline = state.state(binding.owner).packed_for(binding.flags);
        let packed = crate::fx::studio_bridge::heat_owner(binding.owner)
            .zip(studio_heat.as_deref())
            .map_or(baseline, |(owner, heat)| {
                heat.extend_e154_tag(owner, baseline, binding.flags)
            });
        if tag.value != packed {
            tag.value = packed;
        }
    }
}

#[cfg(test)]
mod runtime_tests {
    use super::*;
    use bevy::ecs::system::SystemState;

    #[test]
    fn nearest_live_slot_excludes_pilot_preview_and_pending_import() {
        let mut world = World::new();
        let car = world
            .spawn((
                ModelSlot::new("car", "car.glb"),
                ModelReady,
                VehicleModel(VehicleId(4)),
            ))
            .id();
        let child = world.spawn(ChildOf(car)).id();
        let pilot_slot = world
            .spawn((
                ModelSlot::new("pilot", "player.glb"),
                ModelReady,
                ChildOf(car),
            ))
            .id();
        let pilot = world.spawn(ChildOf(pilot_slot)).id();
        let staged = world.spawn((Visibility::Hidden, ChildOf(car))).id();
        let late_model = world.spawn(ChildOf(staged)).id();
        let ghost = world
            .spawn((
                ModelSlot::new("ghost", "car.glb"),
                ModelReady,
                VehicleModel(VehicleId(5)),
                ModelTint(Handle::default()),
            ))
            .id();
        let ghost_child = world.spawn(ChildOf(ghost)).id();
        let fallback = world.spawn((ModelFallback, ChildOf(car))).id();
        let mut query = SystemState::<Ancestry>::new(&mut world);
        let q = query.get(&world).unwrap();
        assert!(matches!(
            closest_owner(child, &q),
            FoundOwner::Ready(WearOwner::Vehicle(VehicleId(4)), None, "car.glb")
        ));
        assert!(matches!(closest_owner(pilot, &q), FoundOwner::Reject));
        assert!(matches!(closest_owner(late_model, &q), FoundOwner::Pending));
        assert!(matches!(closest_owner(ghost_child, &q), FoundOwner::Reject));
        assert!(matches!(closest_owner(fallback, &q), FoundOwner::Reject));
    }

    #[test]
    fn root_ownership_never_reuses_previous_tool_state() {
        let mut w = World::new();
        let a = w.spawn_empty().id();
        let b = w.spawn_empty().id();
        let mut states = WearStates::default();
        let old = WearOwner::Tool(a, PlayerId(0));
        let new = WearOwner::Tool(b, PlayerId(0));
        states.states.entry(old).or_default().tool_step(true, 1.);
        assert_eq!(states.state(old).heat, 1.);
        assert_eq!(states.state(new).heat, 0.);
        assert_eq!(states.state(WearOwner::Tool(a, PlayerId(1))).heat, 0.);
    }

    #[test]
    fn e226_wear_separates_housings_from_optics_and_stone() {
        for name in ["Paint", "Cream"] {
            assert!(is_candidate(
                Some(&GltfMaterialName(name.into())),
                None,
                None,
                None
            ));
            assert_eq!(
                e226_key(SurfaceOwner::Vehicle, name).unwrap().flags(),
                WEAR | SHARED_DUST | FROST
            );
            assert_eq!(
                e226_key(SurfaceOwner::Tool("feuerzeug"), name)
                    .unwrap()
                    .flags(),
                WEAR | SOOT
            );
        }
        let striker = SurfaceOwner::Tool("feuerstock");
        assert_eq!(e226_key(striker, "Iron").unwrap().flags(), WEAR);
        for name in ["Glow", "Plasma", "Lava", "Glass", "Flint", "Lamp"] {
            assert!(!is_candidate(
                Some(&GltfMaterialName(name.into())),
                None,
                None,
                None
            ));
            assert!(e226_key(striker, name).is_none());
            assert!(e226_key(SurfaceOwner::Vehicle, name).is_none());
        }
    }

    #[test]
    fn roof_is_explicit_and_optics_never_queue() {
        let roof = Name::new("Hangar / RoofExterior");
        let ceiling = Name::new("Hangar / Ceiling");
        assert!(!is_candidate(None, None, None, Some(&roof)));
        assert!(!is_candidate(
            None,
            None,
            Some(&WearStationRoof),
            Some(&ceiling)
        ));
        assert!(is_candidate(
            None,
            None,
            Some(&WearStationRoof),
            Some(&roof)
        ));
        let glass = GltfMaterialName("glass".into());
        assert!(!is_candidate(Some(&glass), None, None, None));
        let matte = GltfMaterialName("steel".into());
        let nozzle = GltfMeshName("HeatGlyphTrim".into());
        let other = GltfMeshName("Cabin / Hinge".into());
        assert!(is_candidate(Some(&matte), Some(&nozzle), None, None));
        assert!(!is_candidate(Some(&matte), Some(&other), None, None));
    }
    #[test]
    fn menu_station_recovered_on_round_entry_without_added_events() {
        use bevy::ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.init_resource::<Pending>();
        world.init_resource::<WearStates>();
        let roof = world
            .spawn((
                Name::new("Hangar / RoofExterior"),
                WearStationRoof,
                Mesh3d(Handle::default()),
                MeshMaterial3d::<StandardMaterial>(Handle::default()),
            ))
            .id();
        let ceiling = world
            .spawn((
                Name::new("Hangar / Ceiling"),
                Mesh3d(Handle::default()),
                MeshMaterial3d::<StandardMaterial>(Handle::default()),
            ))
            .id();
        world.resource_mut::<Pending>().0.insert(roof);
        world
            .resource_mut::<WearStates>()
            .states
            .insert(WearOwner::Station, WearState::exterior_cold());
        world.run_system_once(reset).unwrap();
        assert!(world.resource::<Pending>().0.contains(&roof));
        assert!(world.resource::<WearStates>().states.is_empty());
        // Simulate a missed Added event, but an existing reusable station mesh.
        world.resource_mut::<Pending>().0.clear();
        world.run_system_once(seed_existing).unwrap();
        assert!(world.resource::<Pending>().0.contains(&roof));
        assert!(!world.resource::<Pending>().0.contains(&ceiling));
    }
}
