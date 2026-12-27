//! Solarstrom, Speicher und Laden.
//!
//! Der Host rechnet in kWh: Zellen füllen ihren Speicher vor jedem
//! `SimSet::Systems`, Fahrzeuge entnehmen danach über [`PowerNetwork::request`].
//! Gebäude zeichnet `placement`, hier kommen nur Anzeigen dazu.

use crate::session::types::*;
use bevy::{light::NotShadowCaster, math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

use super::placement::{Buildings, connection_ground_path};
use crate::vehicles::terrain_contact::VolumeContact;
use crate::{
    balancing::Balancing,
    input::HudLines,
    palette,
    planet::{grid::PlanetGrid, ice::IceWorld},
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
    /// liefert die übertragene Energie. Größte tatsächlich lieferfähige Menge,
    /// dann kürzeste Luftlinie, dann ältere Speicher-ID. Ladeleistung je
    /// Speicher und Tick begrenzt; weitere Anfragen sehen das Restbudget.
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
        let rate = values.versorgung.ladeleistung_kw;
        let radius = values.versorgung.versorgungsradius_m;
        let budget = rate * dt / 3600.0;
        if !(wanted_kwh > 0.0
            && wanted_kwh.is_finite()
            && dt > 0.0
            && dt.is_finite()
            && rate > 0.0
            && rate.is_finite()
            && budget > 0.0
            && budget.is_finite()
            && radius >= 0.0
            && radius.is_finite())
        {
            return 0.0;
        }
        let Some(offer) = best_storage(buildings, pos, radius, |id| {
            let Some(stored) = self.stored_kwh.get(&id).copied() else {
                return 0.0;
            };
            let delivered = self.delivered_kwh.get(&id).copied().unwrap_or(0.0);
            if !stored.is_finite() || stored <= 0.0 || !delivered.is_finite() || delivered < 0.0 {
                return 0.0;
            }
            let amount = wanted_kwh.min(stored).min((budget - delivered).max(0.0));
            // No credited energy when either stock or tick ledger cannot
            // represent the transfer. Try another genuinely available store.
            if stored - amount < stored && delivered + amount > delivered {
                amount
            } else {
                0.0
            }
        }) else {
            return 0.0;
        };
        let Some(stored) = self.stored_kwh.get_mut(&offer.id) else {
            return 0.0;
        };
        *stored -= offer.amount;
        let delivered = self.delivered_kwh.entry(offer.id).or_default();
        *delivered = (*delivered + offer.amount).min(budget);
        offer.amount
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
            self.stored_kwh
                .get(&id)
                .is_some_and(|kwh| kwh.is_finite() && *kwh > 0.0)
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

/// A storage's reachable, currently deliverable offer. Distance-only
/// lookups deliberately use a constant score, never reserving a transfer.
#[derive(Clone, Copy)]
struct StorageOffer {
    id: BuildingId,
    position: DVec3,
    distance: f64,
    amount: f64,
}

fn best_storage(
    buildings: &Buildings,
    pos: DVec3,
    radius: f64,
    attainable: impl Fn(BuildingId) -> f64,
) -> Option<StorageOffer> {
    if !pos.is_finite() || radius.is_nan() || radius < 0.0 {
        return None;
    }
    buildings
        .all
        .values()
        .filter_map(|b| {
            if b.kind != BuildKind::Speicher || b.pos.try_normalize().is_none() {
                return None;
            }
            let distance = b.pos.distance(pos);
            if !distance.is_finite() || distance > radius {
                return None;
            }
            let amount = attainable(b.id);
            (amount.is_finite() && amount > 0.0).then_some(StorageOffer {
                id: b.id,
                position: b.pos,
                distance,
                amount,
            })
        })
        .max_by(|a, b| {
            a.amount
                .total_cmp(&b.amount)
                .then_with(|| b.distance.total_cmp(&a.distance))
                .then_with(|| b.id.cmp(&a.id))
        })
}

/// Nächster passender Speicher mit Ort und Luftlinie in Metern.
fn nearest(
    buildings: &Buildings,
    pos: DVec3,
    accept: impl Fn(BuildingId) -> bool,
) -> Option<(BuildingId, DVec3, f64)> {
    best_storage(buildings, pos, f64::INFINITY, |id| {
        if accept(id) { 1.0 } else { 0.0 }
    })
    .map(|offer| (offer.id, offer.position, offer.distance))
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
const CABLE_WIDTH: f32 = 0.12;
const CABLE_LIFT: f64 = 0.075;
/// Kurze Stücke folgen der Kugel
const CABLE_SEGMENT_M: f64 = 8.0;
const PULSE_SPEED_M_S: f64 = 6.0;
const RING_TUBE_M: f32 = 0.07;
const CHARGING: Color = palette::ACCENT_TEAL;

#[derive(Resource)]
struct SolarAssets {
    cable_mesh: Handle<Mesh>,
    sphere: Handle<Mesh>,
    ring: Handle<StandardMaterial>,
    charging: Handle<StandardMaterial>,
    idle: Handle<StandardMaterial>,
    ferrule: Handle<StandardMaterial>,
}

/// Wurzel aller Anzeigen eines Baus.
#[derive(Component)]
struct SolarView;

/// Wandernder Leuchtpunkt von der Zelle zum Speicher.
#[derive(Component)]
struct Pulse {
    cell: BuildingId,
    from: DVec3,
    to: DVec3,
    /// Real cable path in volume rounds, including the small cable lift.
    route: Option<Vec<DVec3>>,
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
        cable_mesh: meshes.add(Cylinder::new(0.5, 1.0)),
        sphere: meshes.add(Sphere::new(0.10)),
        ring: unlit(CHARGING.with_alpha(0.3)),
        charging: unlit(CHARGING),
        idle: materials.add(StandardMaterial {
            base_color: palette::RUBBER,
            perceptual_roughness: 0.92,
            ..default()
        }),
        ferrule: materials.add(StandardMaterial {
            base_color: palette::STEEL_DARK,
            metallic: 0.35,
            perceptual_roughness: 0.58,
            ..default()
        }),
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
    ice: Option<Res<IceWorld>>,
) {
    // Hier statt als `run_if`: im Menü würde die Bedingung die Änderung verbrauchen.
    if !buildings.is_changed() {
        return;
    }
    for entity in &old {
        commands.entity(entity).despawn();
    }
    let planet = grid.radius();
    let terrain = VolumeContact::new(&grid, ice.as_deref());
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
                    });
            }
            BuildKind::Solarzelle { speicher } => {
                let Some(storage) = buildings
                    .all
                    .get(&speicher)
                    .filter(|b| b.kind == BuildKind::Speicher)
                else {
                    continue;
                };
                let (from, to) = (building.pos, storage.pos);
                let route = if let Some(t) = terrain.as_ref() {
                    let Ok(path) = connection_ground_path(t, to, from, true) else {
                        continue;
                    };
                    // Host validates storage→cell; reverse the same path for
                    // flow/pulse cell→storage, avoiding orientation-dependent support samples.
                    Some(
                        path.into_iter()
                            .rev()
                            .map(|p| p + p.normalize() * CABLE_LIFT)
                            .collect::<Vec<_>>(),
                    )
                } else {
                    None
                };
                let pieces = route.as_ref().map_or_else(
                    || (from.distance(to) / CABLE_SEGMENT_M).ceil().max(1.0) as usize,
                    |p| p.len() - 1,
                );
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
                            let a = route.as_ref().map_or_else(
                                || cable_point(from, to, i as f64 / pieces as f64),
                                |p| p[i],
                            );
                            let b = route.as_ref().map_or_else(
                                || cable_point(from, to, (i + 1) as f64 / pieces as f64),
                                |p| p[i + 1],
                            );
                            let along = (b - a).as_vec3();
                            if along.length() < 1e-3 {
                                continue;
                            }
                            parent.spawn((
                                Mesh3d(assets.cable_mesh.clone()),
                                MeshMaterial3d(assets.idle.clone()),
                                Transform::from_translation(((a + b) / 2.0 - from).as_vec3())
                                    .with_rotation(Quat::from_rotation_arc(
                                        Vec3::Y,
                                        along.normalize(),
                                    ))
                                    .with_scale(Vec3::new(
                                        CABLE_WIDTH,
                                        along.length(),
                                        CABLE_WIDTH,
                                    )),
                            ));
                            if i > 0 {
                                // A real, dark compression sleeve around
                                // the curved cable joint, not another pulse.
                                parent.spawn((
                                    Mesh3d(assets.cable_mesh.clone()),
                                    MeshMaterial3d(assets.ferrule.clone()),
                                    Transform::from_translation((a - from).as_vec3())
                                        .with_rotation(Quat::from_rotation_arc(
                                            Vec3::Y,
                                            along.normalize(),
                                        ))
                                        .with_scale(Vec3::new(
                                            CABLE_WIDTH * 1.25,
                                            0.12,
                                            CABLE_WIDTH * 1.25,
                                        )),
                                ));
                            }
                        }
                        parent.spawn((
                            Pulse {
                                cell: building.id,
                                from,
                                to,
                                route: route.clone(),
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

fn update_view(
    time: Res<Time>,
    flow: Res<SolarFlow>,
    mut pulses: Query<(&Pulse, &mut Transform, &mut Visibility)>,
) {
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
            let p = pulse.route.as_ref().map_or_else(
                || cable_point(pulse.from, pulse.to, t),
                |path| {
                    let x = t * (path.len() - 1) as f64;
                    let i = (x.floor() as usize).min(path.len() - 2);
                    path[i].lerp(path[i + 1], x - i as f64)
                },
            );
            transform.translation = (p + p.normalize() * 0.12 - pulse.from).as_vec3();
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

    fn overlap_power(b: &Balancing, reverse: bool) -> (PowerNetwork, Buildings, [DVec3; 2]) {
        let r = b.welt.radius_m as f64;
        let mut buildings = Buildings::default();
        let mut builds = [
            (1, BuildKind::Speicher, point(r, 0.0)),
            (
                2,
                BuildKind::Solarzelle {
                    speicher: BuildingId(1),
                },
                point(r, -5.0),
            ),
            (4, BuildKind::Speicher, point(r, 20.0)),
            (
                5,
                BuildKind::Solarzelle {
                    speicher: BuildingId(4),
                },
                point(r, 25.0),
            ),
        ];
        if reverse {
            builds.reverse();
        }
        for (id, kind, at) in builds {
            insert_building(&mut buildings, id, kind, at);
        }
        // Genuine generation entry point, not forged delivered kWh.
        let mut power = PowerNetwork::default();
        assert_eq!(
            power.charge(&buildings, b, 3600.0),
            BTreeSet::from([BuildingId(2), BuildingId(5)])
        );
        (power, buildings, [point(r, 4.0), point(r, 8.0)])
    }

    #[test]
    fn e231_power_two_overlapping_sources_use_real_available_kwh_and_preserve_balance() {
        let b = values();
        let budget = b.versorgung.ladeleistung_kw / 3600.0;
        for first_fraction in [1.0, 0.25] {
            let mut reference = None;
            for reverse in [false, true] {
                let (mut power, buildings, [first, second]) = overlap_power(&b, reverse);
                let stock = power.stored_kwh.clone();
                assert_eq!(power.supplier(&buildings, &b, first), Some(BuildingId(1)));
                assert_eq!(power.supplier(&buildings, &b, second), Some(BuildingId(1)));
                let a = power.request(&buildings, &b, first, budget * first_fraction, 1.0);
                assert_eq!(a, budget * first_fraction);
                assert_eq!(power.delivered_kwh, BTreeMap::from([(BuildingId(1), a)]));
                assert_eq!(power.stored_kwh[&BuildingId(1)], stock[&BuildingId(1)] - a);
                let c = power.request(&buildings, &b, second, budget, 1.0);
                assert_eq!(c, budget);
                assert_eq!(
                    power.delivered_kwh,
                    BTreeMap::from([(BuildingId(1), a), (BuildingId(4), c)])
                );
                assert_eq!(power.stored_kwh[&BuildingId(4)], stock[&BuildingId(4)] - c);
                let rest = power.request(&buildings, &b, first, budget, 1.0);
                assert_eq!(rest, budget - a);
                let total = a + c + rest;
                assert_eq!(total, 2.0 * budget);
                assert_eq!(
                    power.delivered_kwh,
                    BTreeMap::from([(BuildingId(1), budget), (BuildingId(4), budget)])
                );
                assert_eq!(
                    stock.values().sum::<f64>() - power.stored_kwh.values().sum::<f64>(),
                    total
                );
                assert_eq!(power.request(&buildings, &b, second, budget, 1.0), 0.0);
                if let Some(ref expected) = reference {
                    assert_eq!(&power, expected);
                } else {
                    reference = Some(power.clone());
                }
                // The actual next-generation/tick boundary resets delivery and
                // creates only the two legitimate per-cell generation amounts.
                let old = power.stored_kwh.values().sum::<f64>();
                let add = b.versorgung.solarzelle_kw / 3600.0;
                assert_eq!(
                    power.charge(&buildings, &b, 1.0),
                    BTreeSet::from([BuildingId(2), BuildingId(5)])
                );
                assert!(power.delivered_kwh.is_empty());
                assert!((power.stored_kwh.values().sum::<f64>() - old - 2.0 * add).abs() < 1e-10);
                assert_eq!(power.request(&buildings, &b, second, budget, 1.0), budget);
            }
        }
    }

    #[test]
    fn e231_power_shared_source_stock_and_nonfinite_requests_do_not_double_book() {
        let b = values();
        let budget = b.versorgung.ladeleistung_kw / 3600.0;
        let (mut power, buildings, [first, second]) = overlap_power(&b, false);
        // Legitimate finite, depleted stored-state fixture; request is real.
        power.stored_kwh.insert(BuildingId(4), 0.0);
        let initial = power.stored_kwh[&BuildingId(1)];
        let a = power.request(&buildings, &b, first, budget * 0.25, 1.0);
        let c = power.request(&buildings, &b, second, budget * 2.0, 1.0);
        assert_eq!((a, c), (budget * 0.25, budget * 0.75));
        assert_eq!(a + c, budget);
        assert_eq!(power.stored_kwh[&BuildingId(1)], initial - budget);
        assert_eq!(power.stored_kwh[&BuildingId(4)], 0.0);
        assert_eq!(
            power.delivered_kwh,
            BTreeMap::from([(BuildingId(1), budget)])
        );
        assert_eq!(power.request(&buildings, &b, second, budget, 1.0), 0.0);
        assert!(power.has_supply(&buildings, &b, first)); // stock, not current tick budget
        let (mut power, buildings, _) = overlap_power(&b, false);
        let initial = power.clone();
        for (pos, wanted, dt) in [
            (first, f64::NAN, 1.0),
            (first, -1.0, 1.0),
            (first, budget, -1.0),
            (first, budget, 0.0),
            (first, budget, f64::INFINITY),
            (DVec3::NAN, budget, 1.0),
            (DVec3::ZERO, budget, 1.0),
        ] {
            assert_eq!(power.request(&buildings, &b, pos, wanted, dt), 0.0);
        }
        for rate in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
            let mut values = b.clone();
            values.versorgung.ladeleistung_kw = rate;
            assert_eq!(power.request(&buildings, &values, first, budget, 1.0), 0.0);
        }
        for radius in [f64::NAN, f64::INFINITY, -1.0] {
            let mut values = b.clone();
            values.versorgung.versorgungsradius_m = radius;
            assert_eq!(power.request(&buildings, &values, first, budget, 1.0), 0.0);
        }
        assert_eq!(power, initial);
        // A faulty nearer stock must not block/debit valid farther stock. B's
        // actual finite stock is the limiting amount, not the full rate.
        power.stored_kwh.insert(BuildingId(1), f64::NAN);
        power.stored_kwh.insert(BuildingId(4), budget * 0.5);
        assert_eq!(
            power.request(&buildings, &b, first, budget, 1.0),
            budget * 0.5
        );
        assert!(power.stored_kwh[&BuildingId(1)].is_nan());
        assert_eq!(power.stored_kwh[&BuildingId(4)], 0.0);
        assert_eq!(
            power.delivered_kwh,
            BTreeMap::from([(BuildingId(4), budget * 0.5)])
        );
        assert_eq!(power.request(&buildings, &b, second, budget, 1.0), 0.0);
        // A finite stock with invalid used budget also cannot serve.
        power
            .stored_kwh
            .insert(BuildingId(1), initial.stored_kwh[&BuildingId(1)]);
        for used in [f64::NAN, -1.0, f64::INFINITY] {
            power.delivered_kwh.insert(BuildingId(1), used);
            assert_eq!(power.request(&buildings, &b, first, budget, 1.0), 0.0);
            assert_eq!(
                power.delivered_kwh[&BuildingId(1)].to_bits(),
                used.to_bits()
            );
            assert_eq!(
                power.stored_kwh[&BuildingId(1)],
                initial.stored_kwh[&BuildingId(1)]
            );
        }
    }

    #[test]
    fn e231_power_equal_amount_and_distance_uses_stable_storage_id() {
        let b = values();
        let r = b.welt.radius_m as f64;
        let at = point(r, 0.0);
        let budget = b.versorgung.ladeleistung_kw / 3600.;
        let mut buildings = Buildings::default();
        insert_building(&mut buildings, 9, BuildKind::Speicher, point(r, -10.0));
        insert_building(&mut buildings, 3, BuildKind::Speicher, point(r, 10.0));
        let mut power = PowerNetwork::default();
        power.stored_kwh = BTreeMap::from([(BuildingId(9), budget), (BuildingId(3), budget)]);
        assert_eq!(power.supplier(&buildings, &b, at), Some(BuildingId(3)));
        assert_eq!(power.request(&buildings, &b, at, budget, 1.0), budget);
        assert_eq!(
            power.delivered_kwh,
            BTreeMap::from([(BuildingId(3), budget)])
        );
        assert_eq!(
            power.stored_kwh,
            BTreeMap::from([(BuildingId(3), 0.0), (BuildingId(9), budget)])
        );
    }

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
