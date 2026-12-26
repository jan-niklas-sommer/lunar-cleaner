//! Solarstrom, Speicher und Laden.
//!
//! Der Host rechnet in kWh: Zellen füllen ihren Speicher vor jedem
//! `SimSet::Systems`, Fahrzeuge entnehmen danach über [`PowerNetwork::request`].
//! Gebäude zeichnet `placement`, hier kommen nur Anzeigen dazu.

use crate::session::types::*;
use bevy::{light::NotShadowCaster, math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use super::placement::Buildings;
use crate::{
    balancing::Balancing,
    input::HudLines,
    palette,
    planet::grid::PlanetGrid,
    session::{
        GameState, LocalPlayer, Players, ReplicateAppExt, RoundSetup, SimSet, TICK_HZ, is_authority,
    },
    world_origin::AbsolutePosition,
};

/// Höchstens so oft geht der Ladestand an den Gast.
const PUBLISH_INTERVAL_S: f64 = 0.3;

/// Repliziert als "strom".
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PowerNetwork {
    /// Gespeicherte kWh je Speicher
    pub stored_kwh: BTreeMap<BuildingId, f64>,
    /// In diesem Tick bereits abgegebene kWh je Speicher. Begrenzt die
    /// Ladeleistung und zeigt auch dem Gast die Abgabe.
    pub delivered_kwh: BTreeMap<BuildingId, f64>,
}

/// Zellen, die im letzten Host-Tick tatsächlich Energie in ihren Speicher gegeben haben.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SolarFlow(pub BTreeSet<BuildingId>);

impl PowerNetwork {
    /// Entnimmt höchstens `wanted_kwh` aus einem Speicher in Reichweite und
    /// liefert die übertragene Energie. Ladeleistung je Speicher und Tick begrenzt.
    ///
    /// Mit `bypass_change_detection` aufrufen; das Senden übernimmt [`publish`].
    pub fn request(
        &mut self,
        buildings: &Buildings,
        values: &Balancing,
        pos: DVec3,
        wanted_kwh: f64,
        dt: f64,
    ) -> f64 {
        if !(wanted_kwh > 0.0 && wanted_kwh.is_finite() && dt > 0.0 && dt.is_finite()) {
            return 0.0;
        }
        let Some(id) = self.supplier(buildings, values, pos) else {
            return 0.0;
        };
        let Some(stored) = self.stored_kwh.get_mut(&id) else {
            return 0.0;
        };
        let delivered = self.delivered_kwh.get(&id).copied().unwrap_or(0.0);
        let budget = values.versorgung.ladeleistung_kw * dt / 3600.0 - delivered;
        let amount = wanted_kwh.min(*stored).min(budget);
        if amount <= 0.0 {
            return 0.0;
        }
        *stored -= amount;
        *self.delivered_kwh.entry(id).or_default() += amount;
        amount
    }

    /// Steht bei `pos` ein Speicher mit Energie in Reichweite?
    pub fn has_supply(&self, buildings: &Buildings, values: &Balancing, pos: DVec3) -> bool {
        self.supplier(buildings, values, pos).is_some()
    }

    /// Nächster Speicher, auch außerhalb der Reichweite und auch leer.
    pub fn nearest_storage(&self, buildings: &Buildings, pos: DVec3) -> Option<DVec3> {
        nearest(buildings, pos, |_| true).map(|(_, at, _)| at)
    }

    /// Nächster Speicher mit Energie im Versorgungsradius. Luftlinie, damit
    /// hoch fliegende Fahrzeuge nicht laden.
    fn supplier(
        &self,
        buildings: &Buildings,
        values: &Balancing,
        pos: DVec3,
    ) -> Option<BuildingId> {
        nearest(buildings, pos, |id| {
            self.stored_kwh.get(&id).is_some_and(|kwh| *kwh > 0.0)
        })
        .filter(|(_, _, distance)| *distance <= values.versorgung.versorgungsradius_m)
        .map(|(id, _, _)| id)
    }

    /// Beginnt den Tick: Budgets zurücksetzen, Zellen laden ihren Speicher.
    fn charge(
        &mut self,
        buildings: &Buildings,
        values: &Balancing,
        dt: f64,
    ) -> BTreeSet<BuildingId> {
        self.delivered_kwh.clear();
        let mut active = BTreeSet::new();
        let supply = &values.versorgung;
        for building in buildings.all.values() {
            if building.kind == BuildKind::Speicher {
                self.stored_kwh.entry(building.id).or_insert(0.0);
            }
        }
        for building in buildings.all.values() {
            if let BuildKind::Solarzelle { speicher } = building.kind
                && let Some(stored) = self.stored_kwh.get_mut(&speicher)
                && *stored < supply.speicher_kwh
            {
                let next = (*stored + supply.solarzelle_kw * dt / 3600.0).min(supply.speicher_kwh);
                if next > *stored {
                    active.insert(building.id);
                    *stored = next;
                }
            }
        }
        active
    }
}

/// Nächster passender Speicher mit Ort und Luftlinie in Metern.
fn nearest(
    buildings: &Buildings,
    pos: DVec3,
    accept: impl Fn(BuildingId) -> bool,
) -> Option<(BuildingId, DVec3, f64)> {
    if !pos.is_finite() {
        return None;
    }
    buildings
        .all
        .values()
        .filter(|b| b.kind == BuildKind::Speicher && accept(b.id))
        .map(|b| (b.id, b.pos, b.pos.distance(pos)))
        .min_by(|a, b| a.2.total_cmp(&b.2))
}

pub struct SolarPlugin;

impl Plugin for SolarPlugin {
    fn build(&self, app: &mut App) {
        app.replicate::<PowerNetwork>("strom")
            .replicate_transient::<SolarFlow>("solarfluss")
            .init_resource::<Published>()
            .add_systems(RoundSetup, |mut published: ResMut<Published>| {
                *published = Published::default();
            })
            .add_systems(
                FixedUpdate,
                (
                    // Zwischen den Sets, damit jede Anfrage in `Systems` das
                    // frische Budget sieht, egal in welcher Reihenfolge.
                    charge.after(SimSet::Movement).before(SimSet::Systems),
                    publish.after(SimSet::AfterThaw).before(SimSet::Output),
                )
                    .run_if(is_authority)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(Startup, setup_view)
            .add_systems(
                Update,
                (rebuild_view, update_view, update_hud)
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(OnExit(GameState::Playing), |mut hud: ResMut<HudLines>| {
                hud.clear(HUD_KEY);
            });
    }
}

/// Zuletzt gemeldeter Stand, nur beim Host.
#[derive(Resource, Default)]
struct Published {
    waited_s: f64,
    state: PowerNetwork,
}

fn charge(
    time: Res<Time>,
    buildings: Res<Buildings>,
    values: Res<Balancing>,
    mut power: ResMut<PowerNetwork>,
    mut flow: ResMut<SolarFlow>,
) {
    let active = power
        .bypass_change_detection()
        .charge(&buildings, &values, time.delta_secs_f64());
    if flow.0 != active {
        flow.0 = active;
    }
}

/// Meldet Änderungen gebündelt an die Replikation.
fn publish(time: Res<Time>, mut published: ResMut<Published>, mut power: ResMut<PowerNetwork>) {
    published.waited_s += time.delta_secs_f64();
    if published.waited_s < PUBLISH_INTERVAL_S || published.state == *power {
        return;
    }
    published.waited_s = 0.0;
    published.state = power.clone();
    power.set_changed();
}

// ---------------------------------------------------------------- Darstellung

const HUD_KEY: &str = "strom";
/// Anzeigesäule neben dem Speicher
const BAR_HEIGHT: f32 = 3.0;
const BAR_WIDTH: f32 = 0.4;
const BAR_OFFSET: f32 = 2.6;
const CABLE_WIDTH: f32 = 0.12;
const CABLE_LIFT: f64 = 0.12;
/// Kurze Stücke folgen der Kugel
const CABLE_SEGMENT_M: f64 = 8.0;
const PULSE_SPEED_M_S: f64 = 6.0;
const RING_TUBE_M: f32 = 0.07;
const CHARGING: Color = palette::ACCENT_TEAL;
const DELIVERING: Color = Color::srgb(1.0, 0.78, 0.2);
const IDLE: Color = Color::srgb(0.25, 0.28, 0.35);

#[derive(Resource)]
struct SolarAssets {
    cube: Handle<Mesh>,
    sphere: Handle<Mesh>,
    glass: Handle<StandardMaterial>,
    ring: Handle<StandardMaterial>,
    charging: Handle<StandardMaterial>,
    delivering: Handle<StandardMaterial>,
    idle: Handle<StandardMaterial>,
}

/// Wurzel aller Anzeigen eines Baus.
#[derive(Component)]
struct SolarView;

#[derive(Component)]
struct BarFill(BuildingId);

/// Leuchtet nach dem Zustand des Speichers.
#[derive(Component)]
struct Lamp(BuildingId);

#[derive(Component)]
struct Cable(BuildingId);

/// Wandernder Leuchtpunkt von der Zelle zum Speicher.
#[derive(Component)]
struct Pulse {
    cell: BuildingId,
    from: DVec3,
    to: DVec3,
}

fn setup_view(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut unlit = |color: Color| {
        materials.add(StandardMaterial {
            base_color: color,
            unlit: true,
            alpha_mode: if color.alpha() < 1.0 {
                AlphaMode::Blend
            } else {
                AlphaMode::Opaque
            },
            ..default()
        })
    };
    commands.insert_resource(SolarAssets {
        cube: meshes.add(Cuboid::from_length(1.0)),
        sphere: meshes.add(Sphere::new(0.25)),
        glass: unlit(Color::srgba(0.05, 0.08, 0.16, 0.55)),
        ring: unlit(CHARGING.with_alpha(0.3)),
        charging: unlit(CHARGING),
        delivering: unlit(DELIVERING),
        idle: unlit(IDLE),
    });
}

/// Baut die Anzeigen nach jeder (seltenen) Änderung der Bauten neu auf.
fn rebuild_view(
    mut commands: Commands,
    buildings: Res<Buildings>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    assets: Res<SolarAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    old: Query<Entity, With<SolarView>>,
    mut ring: Local<Option<(f64, f64, Handle<Mesh>)>>,
) {
    // Hier statt als `run_if`: im Menü würde die Bedingung die Änderung verbrauchen.
    if !buildings.is_changed() {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let planet = grid.radius();
    let reach = values.versorgung.versorgungsradius_m;
    let angle = reach / planet;
    if !matches!(&*ring, Some((r, p, _)) if *r == reach && *p == planet) {
        let radius = (planet * angle.sin()) as f32;
        let mesh = Torus {
            minor_radius: RING_TUBE_M,
            major_radius: radius,
        }
        .mesh()
        .minor_resolution(6)
        .major_resolution(96);
        *ring = Some((reach, planet, meshes.add(mesh)));
    }
    let ring = ring.as_ref().unwrap().2.clone();
    // Der Kreis liegt am Boden und damit unter der Tangentialebene.
    let ring_y = (planet * (angle.cos() - 1.0)) as f32 + RING_TUBE_M;

    for building in buildings.all.values() {
        match building.kind {
            BuildKind::Speicher => {
                let up = building.pos.normalize().as_vec3();
                let rotation = Transform::default().looking_to(building.heading.as_vec3(), up);
                commands
                    .spawn((
                        SolarView,
                        DespawnOnExit(GameState::Playing),
                        AbsolutePosition(building.pos),
                        rotation,
                        Visibility::default(),
                    ))
                    .with_children(|parent| {
                        parent.spawn((
                            Mesh3d(ring.clone()),
                            MeshMaterial3d(assets.ring.clone()),
                            Transform::from_xyz(0.0, ring_y, 0.0),
                            NotShadowCaster,
                        ));
                        parent.spawn((
                            Mesh3d(assets.cube.clone()),
                            MeshMaterial3d(assets.glass.clone()),
                            Transform::from_xyz(BAR_OFFSET, BAR_HEIGHT / 2.0, 0.0)
                                .with_scale(Vec3::new(BAR_WIDTH, BAR_HEIGHT, BAR_WIDTH)),
                            NotShadowCaster,
                        ));
                        parent.spawn((
                            BarFill(building.id),
                            Mesh3d(assets.cube.clone()),
                            MeshMaterial3d(assets.charging.clone()),
                            bar_transform(0.0),
                            NotShadowCaster,
                        ));
                        parent.spawn((
                            Lamp(building.id),
                            Mesh3d(assets.sphere.clone()),
                            MeshMaterial3d(assets.idle.clone()),
                            Transform::from_xyz(BAR_OFFSET, BAR_HEIGHT + 0.35, 0.0),
                            NotShadowCaster,
                        ));
                    });
            }
            BuildKind::Solarzelle { speicher } => {
                let Some(storage) = buildings.all.get(&speicher) else {
                    continue;
                };
                let (from, to) = (building.pos, storage.pos);
                let pieces = (from.distance(to) / CABLE_SEGMENT_M).ceil().max(1.0) as usize;
                commands
                    .spawn((
                        SolarView,
                        DespawnOnExit(GameState::Playing),
                        AbsolutePosition(from),
                        Transform::default(),
                        Visibility::default(),
                    ))
                    .with_children(|parent| {
                        for i in 0..pieces {
                            let a = cable_point(from, to, i as f64 / pieces as f64);
                            let b = cable_point(from, to, (i + 1) as f64 / pieces as f64);
                            let along = (b - a).as_vec3();
                            if along.length() < 1e-3 {
                                continue;
                            }
                            parent.spawn((
                                Cable(building.id),
                                Mesh3d(assets.cube.clone()),
                                MeshMaterial3d(assets.idle.clone()),
                                Transform::from_translation(((a + b) / 2.0 - from).as_vec3())
                                    .looking_to(along, a.normalize().as_vec3())
                                    .with_scale(Vec3::new(
                                        CABLE_WIDTH,
                                        CABLE_WIDTH,
                                        along.length(),
                                    )),
                                NotShadowCaster,
                            ));
                        }
                        parent.spawn((
                            Pulse {
                                cell: building.id,
                                from,
                                to,
                            },
                            Mesh3d(assets.sphere.clone()),
                            MeshMaterial3d(assets.charging.clone()),
                            Transform::default(),
                            Visibility::Hidden,
                            NotShadowCaster,
                        ));
                    });
            }
            _ => {}
        }
    }
}

/// Punkt knapp über dem Boden, `t` von 0 (Zelle) bis 1 (Speicher).
fn cable_point(from: DVec3, to: DVec3, t: f64) -> DVec3 {
    from.lerp(to, t).normalize() * (from.length() + CABLE_LIFT)
}

fn bar_transform(fill: f32) -> Transform {
    let height = (BAR_HEIGHT * fill).max(0.01);
    Transform::from_xyz(BAR_OFFSET, height / 2.0, 0.0).with_scale(Vec3::new(
        BAR_WIDTH * 0.7,
        height,
        BAR_WIDTH * 0.7,
    ))
}

fn update_view(
    time: Res<Time>,
    values: Res<Balancing>,
    buildings: Res<Buildings>,
    power: Res<PowerNetwork>,
    flow: Res<SolarFlow>,
    assets: Res<SolarAssets>,
    mut bars: Query<(&BarFill, &mut Transform), Without<Pulse>>,
    mut lamps: Query<(&Lamp, &mut MeshMaterial3d<StandardMaterial>), Without<Cable>>,
    mut cables: Query<(&Cable, &mut MeshMaterial3d<StandardMaterial>), Without<Lamp>>,
    mut pulses: Query<(&Pulse, &mut Transform, &mut Visibility), Without<BarFill>>,
) {
    let capacity = values.versorgung.speicher_kwh;
    let stored = |id: &BuildingId| power.stored_kwh.get(id).copied().unwrap_or(0.0);
    let charging = |id: &BuildingId| {
        flow.0.iter().any(|cell| {
            buildings
                .all
                .get(cell)
                .is_some_and(|b| b.kind == BuildKind::Solarzelle { speicher: *id })
        })
    };

    for (bar, mut transform) in &mut bars {
        let fill = if capacity > 0.0 {
            (stored(&bar.0) / capacity).clamp(0.0, 1.0) as f32
        } else {
            0.0
        };
        transform.set_if_neq(bar_transform(fill));
    }
    for (lamp, mut material) in &mut lamps {
        let wanted = if power.delivered_kwh.contains_key(&lamp.0) {
            &assets.delivering
        } else if charging(&lamp.0) {
            &assets.charging
        } else {
            &assets.idle
        };
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
    }
    for (cable, mut material) in &mut cables {
        let wanted = if flow.0.contains(&cable.0) {
            &assets.charging
        } else {
            &assets.idle
        };
        if material.0 != *wanted {
            material.0 = wanted.clone();
        }
    }
    for (pulse, mut transform, mut visibility) in &mut pulses {
        let active = flow.0.contains(&pulse.cell);
        visibility.set_if_neq(if active {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if active {
            let length = pulse.from.distance(pulse.to).max(0.1);
            let t = (time.elapsed_secs_f64() * PULSE_SPEED_M_S / length).fract();
            transform.translation = (cable_point(pulse.from, pulse.to, t) - pulse.from).as_vec3();
        }
    }
}

fn cell_count(buildings: &Buildings, storage: BuildingId) -> usize {
    buildings
        .all
        .values()
        .filter(|b| b.kind == BuildKind::Solarzelle { speicher: storage })
        .count()
}

/// Werte des nächsten Speichers, solange der lokale Spieler in Reichweite steht.
fn update_hud(
    players: Res<Players>,
    local: Res<LocalPlayer>,
    buildings: Res<Buildings>,
    values: Res<Balancing>,
    power: Res<PowerNetwork>,
    mut hud: ResMut<HudLines>,
) {
    let supply = &values.versorgung;
    let text = players
        .get(local.0)
        .and_then(|player| nearest(&buildings, player.pose.pos, |_| true))
        .filter(|(_, _, distance)| *distance <= supply.versorgungsradius_m)
        .map(|(id, _, _)| {
            let stored = power.stored_kwh.get(&id).copied().unwrap_or(0.0);
            let cells = cell_count(&buildings, id);
            let mut text = format!(
                "Speicher · {} / {:.0} kWh · {cells} {} · {:.0} kW",
                format!("{stored:.1}").replace('.', ","),
                supply.speicher_kwh,
                if cells == 1 {
                    "Solarzelle"
                } else {
                    "Solarzellen"
                },
                cells as f64 * supply.solarzelle_kw,
            );
            if stored >= supply.speicher_kwh {
                text.push_str(" · voll");
            }
            if let Some(kwh) = power.delivered_kwh.get(&id) {
                text.push_str(&format!(" · Abgabe {:.0} kW", kwh * TICK_HZ * 3600.0));
            }
            text
        });
    match text {
        Some(text) if hud.0.get(HUD_KEY) != Some(&text) => hud.set(HUD_KEY, text),
        None if hud.0.contains_key(HUD_KEY) => hud.clear(HUD_KEY),
        _ => {}
    }
}

#[cfg(test)]
mod vehicle_supply_tests {
    use super::*;
    use crate::vehicles::fleet::vehicle_supply_tests::{insert_building, point, values};

    #[test]
    fn solar_charge_budgets_and_orphan_cells() {
        let b = values();
        let r = b.welt.radius_m as f64;
        let at = point(r, 0.0);
        let mut buildings = Buildings::default();
        let store = BuildingId(1);
        insert_building(&mut buildings, 1, BuildKind::Speicher, at);
        insert_building(
            &mut buildings,
            2,
            BuildKind::Solarzelle { speicher: store },
            point(r, 5.0),
        );
        insert_building(
            &mut buildings,
            3,
            BuildKind::Solarzelle {
                speicher: BuildingId(9),
            },
            point(r, 50.0),
        );
        let mut power = PowerNetwork::default();
        let active = power.charge(&buildings, &b, 3600.0);
        assert_eq!(active, BTreeSet::from([BuildingId(2)]));
        assert_eq!(power.stored_kwh.len(), 1);
        let charged = b.versorgung.solarzelle_kw.min(b.versorgung.speicher_kwh);
        assert_eq!(power.stored_kwh[&store], charged);
        assert_eq!(
            power.request(&buildings, &b, point(r, 100.0), 100.0, 1.0),
            0.0
        );
        assert_eq!(power.request(&buildings, &b, at * 2.0, 100.0, 1.0), 0.0);
        let budget = b.versorgung.ladeleistung_kw / 3600.0;
        assert_eq!(
            power.request(&buildings, &b, at, budget * 0.25, 1.0),
            budget * 0.25
        );
        assert_eq!(
            power.request(&buildings, &b, at, budget * 10.0, 1.0),
            budget * 0.75
        );
        assert_eq!(power.request(&buildings, &b, at, budget, 1.0), 0.0);
        assert_eq!(power.stored_kwh[&store], charged - budget);
        power.charge(&buildings, &b, 3600.0);
        assert!(power.delivered_kwh.is_empty());
        power.charge(&buildings, &b, 36_000.0);
        assert_eq!(power.stored_kwh[&store], b.versorgung.speicher_kwh);
        assert!(power.charge(&buildings, &b, 3600.0).is_empty());
        assert_eq!(power.request(&buildings, &b, at, budget, 1.0), budget);
    }
}
