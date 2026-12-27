//! Plasma-Raumschiff: Flug zum Verlegen, Schwebemodus zum Auftauen, Bordakku.

use bevy::{light::NotShadowCaster, math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, f32::consts::FRAC_PI_2};

use super::{
    drive::{self, VehicleVisual},
    fleet::{Driver, Fleet, Vehicle, VehicleKind},
};
use crate::{
    balancing::{Balancing, strata::MaterialId},
    input::{HudLines, Toasts},
    palette,
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{
        GameState, LocalPlayer, Players, ReplicateAppExt, Role, RoundSetup, SimSet, SnapshotEpoch,
        TickHits, TickThaw, TickVolume, is_authority, types::*,
    },
    supply::{placement::Buildings, solar::PowerNetwork},
    tools::{thermal, use_tool::arc_m},
    world_origin::AbsolutePosition,
};

/// Schwebehöhe der Unterseite über dem Boden.
const HOVER_M: f64 = 5.0;
/// Bis hierhin gilt die Schwebehöhe als erreicht.
const HOVER_TOLERANCE_M: f64 = 0.05;
/// Höhenwechsel: Annäherung je Sekunde, begrenztes Steigen und Sinken.
const CLIMB_RATE: f64 = 1.5;
const CLIMB_MAX: f64 = 25.0;
const CLIMB_MIN: f64 = 0.5;
/// Langsamer gilt als Stillstand.
const STANDSTILL: f64 = 0.001;
/// Höchstes Tempo beim Laden.
const CHARGE_SPEED: f64 = 0.5;
/// Kürzere Wege sammeln sich bis zum nächsten Tick an.
const MIN_LANE_M: f64 = 0.001;
/// Bis zu diesem Knick schließen Bahnen in Kurven lückenlos an.
const MAX_BEND: f64 = 0.35;
/// Ab diesem Ladestand abwärts zeigt das HUD den nächsten Speicher.
const LOW_ENERGY: f64 = 0.25;
const HUD_KEY: &str = "raumschiff";

pub struct ShipPlugin;

impl Plugin for ShipPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShipTracks>()
            .init_resource::<BreathCount>()
            .init_resource::<ShipVolumeWindows>()
            .init_resource::<ShipVolumeCursor>()
            .replicate_transient::<ShipVolumeNotices>("raumschiff_volumen_feedback")
            .add_systems(Startup, create_assets)
            .add_systems(RoundSetup, reset_round)
            .add_systems(
                FixedUpdate,
                (
                    move_ships
                        .in_set(SimSet::Movement)
                        .after(drive::begin_vehicle_tick),
                    charge_ships.in_set(SimSet::Systems),
                    thaw_with_ships.in_set(SimSet::Tools),
                    count_breaths.in_set(SimSet::Output),
                    confirmed_ship_volume
                        .in_set(SimSet::AfterThaw)
                        .run_if(is_authority),
                    show_ship_volume.in_set(SimSet::Output),
                ),
            )
            .add_systems(
                Update,
                (spawn_ships, update_ships, show_hud)
                    .chain()
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(OnExit(GameState::Playing), clear_hud);
    }
}

/// Ende der bisherigen Plasmabahn. Nur beim Host, nicht repliziert.
#[derive(Clone, Copy)]
struct Track {
    /// Einheitsvektor
    at: DVec3,
    /// Richtung der letzten Bahn, null vor der ersten
    heading: DVec3,
}

/// Nur Schiffe, die gerade arbeiten. Jede Unterbrechung entfernt den Eintrag.
#[derive(Resource, Default)]
struct ShipTracks(BTreeMap<VehicleId, Track>);

/// Messung für die einmalige Einblendung beim lokalen Fahrer.
#[derive(Resource, Default)]
struct BreathCount {
    vehicle: Option<VehicleId>,
    seconds: f64,
    area_m2: f64,
    shown: bool,
}

fn reset_round(
    mut commands: Commands,
    mut tracks: ResMut<ShipTracks>,
    mut breaths: ResMut<BreathCount>,
    mut volume_windows: ResMut<ShipVolumeWindows>,
    mut volume_cursor: ResMut<ShipVolumeCursor>,
    roots: Query<Entity, With<ShipRoot>>,
) {
    tracks.0.clear();
    *breaths = BreathCount::default();
    *volume_windows = ShipVolumeWindows::default();
    *volume_cursor = ShipVolumeCursor::default();
    for root in &roots {
        commands.entity(root).try_despawn();
    }
}

fn is_ship(vehicle: &Vehicle) -> bool {
    vehicle.kind == VehicleKind::Raumschiff
}

fn altitude(vehicle: &Vehicle, radius: f64) -> f64 {
    vehicle.pos.length() - radius
}

fn flight_altitude(vehicle: &Vehicle, values: &Balancing) -> f64 {
    vehicle
        .settings(values)
        .flughoehe_m
        .expect("fahrzeuge.raumschiff.flughoehe_m fehlt")
        .max(HOVER_M)
}

/// Weiche Annäherung, die ihr Ziel genau erreicht.
fn approach_altitude(current: f64, target: f64, dt: f64) -> f64 {
    let gap = target - current;
    let step = (gap.abs() * CLIMB_RATE).clamp(CLIMB_MIN, CLIMB_MAX) * dt;
    if gap.abs() <= step {
        target
    } else {
        current + step * gap.signum()
    }
}

fn move_ships(
    time: Res<Time>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    mut fleet: ResMut<Fleet>,
) {
    use super::terrain_contact::{VolumeContact, constrain_flight, constrain_ground, flight_floor};
    let (radius, dt) = (grid.radius(), time.delta_secs_f64());
    let terrain = VolumeContact::new(&grid, ice.as_deref());
    let ids: Vec<_> = ship_ids(&fleet);
    for id in ids {
        let mut ship = fleet.all[&id].clone();
        let fly = ship.intent.fly;
        let before = ship.clone();
        let (floor, hover) = if let Some(contact) = &terrain {
            let spec = contact.profile().strata.fahrwerk.vehicle(ship.kind);
            let Some(floor) = flight_floor(contact, spec, ship.pos, ship.forward) else {
                continue;
            };
            (floor, spec.abstand_m)
        } else {
            (radius, HOVER_M)
        };
        let current = altitude(&ship, floor);
        let target = if fly {
            flight_altitude(&ship, &values).max(hover)
        } else {
            hover
        };
        let parked = ship.speed.abs() < STANDSTILL
            && ship.intent.throttle == 0.0
            && ship.intent.steer == 0.0
            && (current - target).abs() < 1e-6;
        if parked {
            // Geparkte Schiffe lösen keine Übertragung aus.
            ship.speed = 0.0;
            ship.flying = fly;
        } else {
            let max_speed = if fly {
                ship.settings(&values)
                    .flugtempo_m_pro_s
                    .expect("fahrzeuge.raumschiff.flugtempo_m_pro_s fehlt")
            } else {
                ship.max_speed(&values)
            };
            let height = approach_altitude(current, target, dt);
            let proposed_altitude = if terrain.is_some() {
                floor + height - radius
            } else {
                height
            };
            drive::drive_surface(&mut ship, radius, max_speed, proposed_altitude, dt);
            ship.pos = ship.pos.normalize() * (floor + height);
            if let Some(contact) = &terrain {
                if fly || before.flying || height > hover + HOVER_TOLERANCE_M {
                    constrain_flight(contact, &before, &mut ship, false);
                } else {
                    constrain_ground(contact, &before, &mut ship, dt);
                }
                let spec = contact.profile().strata.fahrwerk.vehicle(ship.kind);
                ship.flying = fly
                    || flight_floor(contact, spec, ship.pos, ship.forward).is_none_or(|ground| {
                        ship.pos.length() > ground + hover + HOVER_TOLERANCE_M
                    });
            } else {
                ship.flying = fly || height > HOVER_M + HOVER_TOLERANCE_M;
            }
        }
        if fleet.all[&id] != ship {
            fleet.all.insert(id, ship);
        }
    }
}

fn ship_ids(fleet: &Fleet) -> Vec<VehicleId> {
    fleet
        .all
        .values()
        .filter(|v| is_ship(v))
        .map(|v| v.id)
        .collect()
}

fn charge_ships(
    time: Res<Time>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    buildings: Res<Buildings>,
    mut power: ResMut<PowerNetwork>,
    mut fleet: ResMut<Fleet>,
    mut transfers: Option<ResMut<crate::fx::machines::MachineSupplyTick>>,
    ice: Option<Res<IceWorld>>,
) {
    let dt = time.delta_secs_f64();
    let contact = super::terrain_contact::VolumeContact::new(&grid, ice.as_deref());
    for id in ship_ids(&fleet) {
        let ship = &fleet.all[&id];
        let capacity = ship.capacity(&values);
        let wanted = capacity - ship.energy;
        if ship.flying || ship.intent.fly || ship.speed.abs() > CHARGE_SPEED || wanted <= 0.0 {
            continue;
        }
        // Reichweite gilt am Boden, nicht ab der Schwebehöhe.
        let ground = if let Some(t) = contact.as_ref() {
            if !super::terrain_contact::work_ready(t, ship) {
                continue;
            }
            let spec = t.profile().strata.fahrwerk.vehicle(ship.kind);
            let Some(frame) =
                super::terrain_contact::support_frame(t, spec, ship.pos, ship.forward)
            else {
                continue;
            };
            ship.pos.normalize() * frame.radius_m
        } else {
            ship.pos.normalize() * grid.radius()
        };
        // Wann der Speicherstand gesendet wird, entscheidet das Stromnetz.
        let got = power
            .bypass_change_detection()
            .request(&buildings, &values, ground, wanted, dt)
            .min(wanted);
        if got > 0.0 {
            let ship = fleet.all.get_mut(&id).unwrap();
            ship.energy = (ship.energy + got).min(capacity);
            if let Some(tick) = transfers.as_mut() {
                tick.record(id, got);
            }
        }
    }
}

fn thaw_with_ships(
    time: Res<Time>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    mut fleet: ResMut<Fleet>,
    ice: Option<Res<IceWorld>>,
    mut tracks: ResMut<ShipTracks>,
    mut hits: ResMut<TickHits>,
) {
    let (radius, dt) = (grid.radius(), time.delta_secs_f64());
    let volume = ice.as_deref().and_then(IceWorld::volume);
    let contact = super::terrain_contact::VolumeContact::new(&grid, ice.as_deref());
    tracks.0.retain(|id, _| fleet.all.contains_key(id));
    for id in ship_ids(&fleet) {
        let ship = &fleet.all[&id];
        let max_speed = ship.max_speed(&values);
        let working = ship.intent.work
            && !ship.intent.fly
            && !ship.flying
            && ship.driver.is_some()
            && ship.energy > 0.0
            && contact.as_ref().is_none_or(|c|super::terrain_contact::work_ready(c,ship))
            // Nach der Landung erst auf Schwebetempo abbremsen.
            && ship.speed.abs() <= max_speed * 1.05;
        if !working {
            tracks.0.remove(&id);
            if ship.working {
                fleet.all.get_mut(&id).unwrap().working = false;
            }
            continue;
        }

        let need = ship
            .settings(&values)
            .verbrauch_kw
            .expect("fahrzeuge.raumschiff.verbrauch_kw fehlt")
            * dt
            / 3600.0;
        let share = if need > 0.0 {
            (ship.energy / need).min(1.0)
        } else {
            1.0
        };
        let energy = (ship.energy - need * share).max(0.0);
        let width_m = ship.width_m(&values);
        let here = ship.pos.normalize();

        let track = tracks.0.entry(id).or_insert(Track {
            at: here,
            heading: DVec3::ZERO,
        });
        // Teilenergie reicht nur für den Anfang des Wegs.
        let to = track.at.lerp(here, share).normalize();
        let length = track.at.distance(to) * radius;
        if length > MIN_LANE_M {
            let heading = (to - track.at).normalize();
            let bend = heading.angle_between(track.heading);
            // In Kurven überlappen, sonst bleiben außen Keile stehen.
            let overlap = if track.heading != DVec3::ZERO && bend < MAX_BEND {
                width_m * 0.5 * bend.tan()
            } else {
                0.0
            };
            // Nur der mit verfügbarer Energie zurückgelegte Mittelpfad,
            // nicht der geometrische Überlapp in der Kurve, liefert Wärme.
            let worked_m2 = width_m * arc_m(track.at, to, radius);
            match volume
                .map(|v| thermal::vehicle_hit(&v.profile, ship.kind.key(), worked_m2))
                .transpose()
            {
                Ok(thermal) => hits.0.push(SurfaceHit {
                    cause: Cause::Vehicle(id),
                    shape: HitShape::Lane {
                        from: (track.at - heading * (overlap / radius)).normalize(),
                        to,
                        width_m,
                    },
                    max_area_m2: None,
                    thermal,
                }),
                Err(reason) => error!("Schwebe-Wärmeangebot verworfen: {reason}"),
            }
            *track = Track { at: to, heading };
        }

        if !ship.working || ship.energy != energy {
            let ship = fleet.all.get_mut(&id).unwrap();
            ship.working = true;
            ship.energy = energy;
        }
    }
}

fn local_ship(fleet: &Fleet, player: PlayerId) -> Option<&Vehicle> {
    fleet
        .all
        .values()
        .find(|v| is_ship(v) && v.driver == Some(Driver::Player(player)))
}

/// Latest authoritative per-driver notice, not saved. A snapshot may carry
/// this transient result, but local epoch/receipt baselining never replays it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
struct ShipVolumeNotice {
    vehicle: VehicleId,
    receipt_seq: u64,
    seconds: f64,
    direct_m3: f64,
}
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct ShipVolumeNotices(BTreeMap<PlayerId, ShipVolumeNotice>);
#[derive(Default)]
struct ShipVolumeWindow {
    vehicle: Option<VehicleId>,
    seconds: f64,
    direct: [f64; 8],
    last_positive: Option<u64>,
}
#[derive(Resource, Default)]
struct ShipVolumeWindows {
    epoch: Option<u64>,
    last_receipt: Option<u64>,
    active: BTreeMap<PlayerId, ShipVolumeWindow>,
}
#[derive(Resource, Default)]
struct ShipVolumeCursor {
    epoch: Option<u64>,
    player: Option<PlayerId>,
    seen: Option<u64>,
}

/// The volume-mode area bridge deliberately reports zero square metres.
/// Aggregate only the current, genuinely booked E97/E101 receipt's direct
/// material amounts by producing ship. Guests receive aggregate receipts,
/// not the per-cause deltas, so this must run solely on the authority before
/// Output. No rewards, no synthetic surface-area conversion, no auto/rest.
fn confirmed_ship_volume(
    role: Res<Role>,
    epoch: Res<SnapshotEpoch>,
    time: Res<Time>,
    values: Res<Balancing>,
    ice: Res<IceWorld>,
    fleet: Res<Fleet>,
    players: Res<Players>,
    tick: Res<TickVolume>,
    mut windows: ResMut<ShipVolumeWindows>,
    mut notices: ResMut<ShipVolumeNotices>,
) {
    if *role == Role::Guest {
        return;
    }
    let Some(volume) = ice.volume() else {
        return;
    };
    if windows.epoch != Some(epoch.0) {
        windows.epoch = Some(epoch.0);
        windows.last_receipt = volume.accounting.last_seq();
        windows.active.clear();
        return;
    }
    let dt = time.delta_secs_f64();
    if !dt.is_finite() || dt <= 0. {
        return;
    }
    let mut actual = BTreeMap::<VehicleId, [f64; 8]>::new();
    let mut receipt_seq = None;
    if let Some(receipt) = &tick.receipt {
        // Reject historic/duplicate tick data and a mismatched receipt before
        // either time accumulation or adding direct quantities. No partial
        // acceptance if the per-material batch doesn't match its booking.
        if windows.last_receipt.is_some_and(|seq| receipt.seq <= seq) {
            return;
        }
        if volume.accounting.last_seq() != Some(receipt.seq)
            || volume.accounting.last_receipt.as_ref() != Some(receipt)
        {
            windows.active.clear();
            return;
        }
        windows.last_receipt = Some(receipt.seq);
        let mut totals = [0.; 8];
        for delta in &tick.deltas {
            for m in MaterialId::ALL {
                let value = delta.direct_m3(m);
                if !value.is_finite() || value < 0. {
                    windows.active.clear();
                    return;
                }
                totals[m.index()] += value;
                if let Cause::Vehicle(id) = delta.cause {
                    actual.entry(id).or_default()[m.index()] += value;
                }
            }
        }
        for m in MaterialId::ALL {
            let sum = totals[m.index()];
            let booked = receipt.materials[m.index()].direct_m3;
            if !sum.is_finite()
                || !booked.is_finite()
                || booked < 0.
                || (sum - booked).abs() > 1e-8 * sum.abs().max(booked.abs()).max(1.)
            {
                windows.active.clear();
                return;
            }
        }
        receipt_seq = Some(receipt.seq);
    } else if !tick.deltas.is_empty() {
        // An unbooked/rolled-back hit isn't a result.
        windows.active.clear();
        return;
    }
    let eligible = |p: PlayerId, v: &Vehicle| {
        is_ship(v)
            && v.working
            && !v.flying
            && !v.intent.fly
            && v.speed.abs() >= v.max_speed(&values) * 0.9
            && players
                .get(p)
                .is_some_and(|player| player.connected && player.vehicle == Some(v.id))
    };
    windows.active.retain(|p, w| {
        !notices.0.contains_key(p)
            && w.vehicle
                .and_then(|id| fleet.all.get(&id))
                .is_some_and(|v| v.driver == Some(Driver::Player(*p)) && eligible(*p, v))
    });
    for v in fleet.all.values() {
        let Some(Driver::Player(player)) = v.driver else {
            continue;
        };
        if notices.0.contains_key(&player) || !eligible(player, v) {
            continue;
        }
        let direct = actual.get(&v.id).copied().unwrap_or_default();
        let positive = direct.iter().any(|q| *q > 0.);
        // Begin at the first positive, confirmed material touch. Later zero
        // ticks in a continuous real working interval add only elapsed time,
        // never invented volume. Stop/seat change discards partial window.
        if !positive && !windows.active.contains_key(&player) {
            continue;
        }
        let w = windows.active.entry(player).or_default();
        if w.vehicle != Some(v.id) {
            *w = ShipVolumeWindow {
                vehicle: Some(v.id),
                ..default()
            };
        }
        if positive {
            for (i, q) in direct.into_iter().enumerate() {
                w.direct[i] += q;
            }
            w.last_positive = receipt_seq;
        }
        if w.last_positive.is_none() {
            continue;
        }
        w.seconds += dt;
        if w.seconds < 1. - 1e-6 {
            continue;
        }
        let direct_m3 = w.direct.iter().sum::<f64>();
        if direct_m3.is_finite() && direct_m3 > 0. {
            notices.0.insert(
                player,
                ShipVolumeNotice {
                    vehicle: v.id,
                    receipt_seq: w.last_positive.unwrap(),
                    seconds: w.seconds,
                    direct_m3,
                },
            );
        }
    }
    windows.active.retain(|p, _| !notices.0.contains_key(p));
}
fn ship_volume_text(notice: ShipVolumeNotice) -> String {
    let seconds = format!("{:.1}", notice.seconds).replace('.', ",");
    let amount = if notice.direct_m3 >= 0.001 {
        format!("{:.3} m³", notice.direct_m3)
    } else {
        // Exact SI volume unit conversion only, never square metres->volume.
        format!("{:.1} cm³", notice.direct_m3 * 1_000_000.)
    }
    .replace('.', ",");
    format!("{seconds} s Schwebearbeit: {amount} direkt abgetragen")
}
fn show_ship_volume(
    epoch: Res<SnapshotEpoch>,
    local: Res<LocalPlayer>,
    ice: Res<IceWorld>,
    notices: Res<ShipVolumeNotices>,
    mut cursor: ResMut<ShipVolumeCursor>,
    mut toasts: ResMut<Toasts>,
) {
    if ice.volume().is_none() {
        return;
    }
    let notice = notices.0.get(&local.0).copied();
    if cursor.epoch != Some(epoch.0) || cursor.player != Some(local.0) {
        // A join/rejoin/save snapshot can contain the most recent result, but
        // it must not appear as a fresh toast after installing that snapshot.
        cursor.epoch = Some(epoch.0);
        cursor.player = Some(local.0);
        cursor.seen = notice.map(|n| n.receipt_seq);
        return;
    }
    let Some(n) = notice else {
        return;
    };
    if cursor.seen.is_some_and(|seq| n.receipt_seq <= seq) {
        return;
    }
    cursor.seen = Some(n.receipt_seq);
    if n.direct_m3.is_finite()
        && n.direct_m3 > 0.
        && n.seconds.is_finite()
        && n.seconds >= 1. - 1e-6
    {
        toasts.0.push(ship_volume_text(n));
    }
}

/// Legacy area worlds retain their original breath-equivalent measure.
/// In volume worlds the dedicated committed direct-volume notice above is
/// intentionally independent of the old zero-area completion bridge.
fn count_breaths(
    time: Res<Time>,
    values: Res<Balancing>,
    local: Res<LocalPlayer>,
    fleet: Res<Fleet>,
    thaw: Res<TickThaw>,
    ice: Option<Res<IceWorld>>,
    mut count: ResMut<BreathCount>,
    mut toasts: ResMut<Toasts>,
) {
    if count.shown || ice.as_deref().is_some_and(|i| i.volume().is_some()) {
        return;
    }
    let ship = local_ship(&fleet, local.0)
        .filter(|s| s.working && s.speed.abs() >= s.max_speed(&values) * 0.9);
    let Some(ship) = ship else {
        if count.vehicle.is_some() {
            *count = BreathCount::default();
        }
        return;
    };
    if count.vehicle != Some(ship.id) {
        *count = BreathCount {
            vehicle: Some(ship.id),
            ..default()
        };
    }
    let area: f64 = thaw
        .0
        .iter()
        .filter(|d| d.cause == Cause::Vehicle(ship.id))
        .map(|d| d.direct_m2)
        .sum();
    if count.area_m2 + area <= 0.0 {
        return; // Die Sekunde beginnt mit dem ersten frischen Eis.
    }
    count.area_m2 += area;
    count.seconds += time.delta_secs_f64();
    if count.seconds < 1.0 - 1e-6 {
        return;
    }
    let breath = values
        .werkzeuge
        .get("atem")
        .and_then(|t| Some(t.m2_pro_s? * t.intervall_s?))
        .filter(|area| *area > 0.0)
        .expect("werkzeuge.atem braucht m2_pro_s und intervall_s");
    let breaths = (count.area_m2 / breath).round() as u64;
    if breaths == 0 {
        *count = BreathCount::default();
        return;
    }
    count.shown = true;
    toasts
        .0
        .push(format!("Das waren {} Atemzüge", grouped(breaths)));
}

/// Tausenderpunkte: 100000 → "100.000"
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            text.push('.');
        }
        text.push(digit);
    }
    text
}

fn charge_level(ship: &Vehicle, values: &Balancing) -> f64 {
    let capacity = ship.capacity(values);
    if capacity > 0.0 {
        (ship.energy / capacity).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn show_hud(
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    local: Res<LocalPlayer>,
    fleet: Res<Fleet>,
    buildings: Res<Buildings>,
    mut lines: ResMut<HudLines>,
) {
    let Some(ship) = local_ship(&fleet, local.0) else {
        if lines.0.contains_key(HUD_KEY) {
            lines.clear(HUD_KEY);
        }
        return;
    };
    let mode = match (ship.intent.fly, ship.flying) {
        (true, _) => "Flugmodus",
        (false, true) => "Landeanflug",
        // Den tatsächlichen Arbeitszustand zeigt allein die rechte Telemetrie
        // direkt aus Fleet; eine doppelte HudLines-Anzeige kann veraltet sein.
        (false, false) => "Schwebemodus",
    };
    let level = charge_level(ship, &values);
    let mut text = format!("Raumschiff: {mode} · Akku {:.0} %", (level * 100.0).ceil());
    if level <= LOW_ENERGY {
        let here = ship.pos.normalize();
        let nearest = buildings
            .all
            .values()
            .filter(|b| b.kind == BuildKind::Speicher)
            .map(|b| here.angle_between(b.pos) * grid.radius())
            .min_by(f64::total_cmp);
        text += &match nearest {
            Some(distance) => format!(" · nächster Speicher {distance:.0} m"),
            None => " · kein Speicher gebaut".into(),
        };
    }
    if lines.0.get(HUD_KEY) != Some(&text) {
        lines.set(HUD_KEY, text);
    }
}

fn clear_hud(mut lines: ResMut<HudLines>) {
    lines.clear(HUD_KEY);
}

// ---- Blockout ----

const HULL: Color = Color::srgb_u8(0x5B, 0x64, 0x80);
const DARK: Color = Color::srgb_u8(0x1E, 0x22, 0x30);
const FLIGHT_GLOW: LinearRgba = LinearRgba::rgb(6.0, 2.0, 0.4);
const HOVER_GLOW: LinearRgba = LinearRgba::rgb(0.4, 3.5, 2.8);
const LOW_GLOW: LinearRgba = LinearRgba::rgb(5.0, 0.3, 0.2);
const PLASMA_GLOW: LinearRgba = LinearRgba::rgb(3.0, 0.8, 5.0);
const BATTERY_M: f32 = 9.0;
const CURTAIN_DEPTH_M: f32 = 0.5;

#[derive(Resource)]
struct ShipAssets {
    /// Einheitswürfel und -zylinder, skaliert für alle Teile
    cube: Handle<Mesh>,
    cylinder: Handle<Mesh>,
    hull: Handle<StandardMaterial>,
    dark: Handle<StandardMaterial>,
    flight: Handle<StandardMaterial>,
    hover: Handle<StandardMaterial>,
    low: Handle<StandardMaterial>,
    plasma: Handle<StandardMaterial>,
}

#[derive(Component)]
struct ShipRoot;

#[derive(Component)]
struct ShipPart {
    id: VehicleId,
    kind: PartKind,
}

#[derive(Clone, Copy)]
enum PartKind {
    /// Triebwerk: im Schwebemodus nach unten, im Flug nach hinten gerichtet
    Engine,
    /// Leuchtet je nach Betriebsart
    ModeLight,
    /// Ausleger in Arbeitsbreite
    Boom,
    Curtain,
    Battery,
}

fn create_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut glow = |emissive: LinearRgba, alpha: f32| {
        materials.add(StandardMaterial {
            base_color: palette::ACCENT_TEAL.with_alpha(alpha),
            emissive,
            alpha_mode: if alpha < 1.0 {
                AlphaMode::Blend
            } else {
                AlphaMode::Opaque
            },
            ..default()
        })
    };
    let (flight, hover, low) = (
        glow(FLIGHT_GLOW, 1.0),
        glow(HOVER_GLOW, 1.0),
        glow(LOW_GLOW, 1.0),
    );
    let plasma = glow(PLASMA_GLOW, 0.45);
    commands.insert_resource(ShipAssets {
        cube: meshes.add(Cuboid::from_length(1.0)),
        cylinder: meshes.add(Cylinder::new(0.5, 1.0)),
        hull: materials.add(HULL),
        dark: materials.add(DARK),
        flight,
        hover,
        low,
        plasma,
    });
}

/// Lage und Größe im Schiff: x rechts, y oben, vorwärts -z, Unterseite bei 0.
fn placed(x: f32, y: f32, z: f32, size: Vec3) -> Transform {
    Transform::from_xyz(x, y, z).with_scale(size)
}

fn spawn_ships(
    mut commands: Commands,
    assets: Res<ShipAssets>,
    fleet: Res<Fleet>,
    visuals: Query<&VehicleVisual>,
) {
    if !fleet.is_changed() {
        return;
    }
    for ship in fleet.all.values().filter(|v| is_ship(v)) {
        if visuals.iter().any(|v| v.0 == ship.id) {
            continue;
        }
        let id = ship.id;
        let part = |kind| ShipPart { id, kind };
        let cube = || Mesh3d(assets.cube.clone());
        let cylinder = || Mesh3d(assets.cylinder.clone());
        let material = |handle: &Handle<StandardMaterial>| MeshMaterial3d(handle.clone());
        commands
            .spawn((
                Name::new("Plasma-Raumschiff"),
                ShipRoot,
                VehicleVisual(id),
                AbsolutePosition(ship.pos),
                Transform::default(),
                Visibility::default(),
                DespawnOnExit(GameState::Playing),
            ))
            .with_children(|root| {
                root.spawn(crate::models::work::slot(ship))
                    .with_children(|slot| {
                        slot.spawn((
                            crate::models::registry::ModelFallback,
                            Transform::default(),
                            Visibility::Inherited,
                        ))
                        .with_children(|root| {
                            for (x, y, z, size) in [
                                (0.0, 1.2, 0.5, Vec3::new(10.0, 1.8, 19.0)),
                                (0.0, 1.1, 2.5, Vec3::new(18.0, 0.8, 9.0)),
                                (0.0, 2.6, 2.0, Vec3::new(6.0, 1.0, 9.0)),
                            ] {
                                root.spawn((cube(), material(&assets.hull), placed(x, y, z, size)));
                            }
                            // Kanzel vorne
                            root.spawn((
                                cube(),
                                material(&assets.dark),
                                placed(0.0, 2.5, -5.0, Vec3::new(4.0, 1.2, 4.0)),
                            ));
                            // Betriebsart als Streifen an beiden Seiten
                            for x in [-5.1, 5.1] {
                                root.spawn((
                                    part(PartKind::ModeLight),
                                    cube(),
                                    material(&assets.hover),
                                    placed(x, 1.5, -5.5, Vec3::new(0.2, 0.4, 6.0)),
                                ));
                            }
                            for (x, z) in [(-8.5, -1.0), (8.5, -1.0), (-8.5, 6.5), (8.5, 6.5)] {
                                root.spawn((
                                    part(PartKind::Engine),
                                    Transform::from_xyz(x, 1.4, z),
                                    Visibility::default(),
                                ))
                                .with_children(|engine| {
                                    engine.spawn((
                                        cylinder(),
                                        material(&assets.dark),
                                        placed(0.0, 0.0, 0.0, Vec3::new(2.4, 2.4, 2.4)),
                                    ));
                                    engine.spawn((
                                        part(PartKind::ModeLight),
                                        cylinder(),
                                        material(&assets.hover),
                                        NotShadowCaster,
                                        placed(0.0, -1.3, 0.0, Vec3::new(1.8, 0.4, 1.8)),
                                    ));
                                });
                            }
                            // Akku auf dem Dach, auch von hinten lesbar
                            root.spawn((
                                cube(),
                                material(&assets.dark),
                                placed(0.0, 3.3, 6.0, Vec3::new(BATTERY_M + 0.6, 0.5, 1.6)),
                            ));
                            root.spawn((
                                part(PartKind::Battery),
                                cube(),
                                material(&assets.hover),
                                NotShadowCaster,
                                placed(0.0, 3.5, 6.1, Vec3::new(BATTERY_M, 0.6, 1.6)),
                            ));
                            root.spawn((
                                part(PartKind::Boom),
                                cube(),
                                material(&assets.dark),
                                placed(0.0, 0.15, 0.0, Vec3::new(1.0, 0.3, 1.0)),
                            ));
                        });
                    });
                root.spawn((
                    part(PartKind::Curtain),
                    cube(),
                    material(&assets.plasma),
                    NotShadowCaster,
                    Transform::default(),
                    Visibility::Hidden,
                ));
            });
    }
}

fn update_ships(
    assets: Res<ShipAssets>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    ice: Option<Res<IceWorld>>,
    fleet: Res<Fleet>,
    mut parts: Query<(
        &ShipPart,
        &mut Transform,
        &mut Visibility,
        Option<&mut MeshMaterial3d<StandardMaterial>>,
    )>,
) {
    for (part, mut transform, mut visibility, material) in &mut parts {
        let Some(ship) = fleet.all.get(&part.id).filter(|v| is_ship(v)) else {
            continue;
        };
        let mut place = *transform;
        let mut visible = true;
        let mut look = None;
        let contact = super::terrain_contact::VolumeContact::new(&grid, ice.as_deref());
        let (floor, hover) = if let Some(c) = &contact {
            let spec = c.profile().strata.fahrwerk.vehicle(ship.kind);
            let Some(floor) = super::terrain_contact::flight_floor(c, spec, ship.pos, ship.forward)
            else {
                continue;
            };
            (floor, spec.abstand_m)
        } else {
            (grid.radius(), HOVER_M)
        };
        match part.kind {
            PartKind::Engine => {
                let range = (flight_altitude(ship, &values) - hover).max(1.0);
                // Schon im ersten Drittel des Steigflugs ganz geschwenkt
                let tilt = (altitude(ship, floor) - hover) / range * 3.0;
                place.rotation = Quat::from_rotation_x(-FRAC_PI_2 * tilt.clamp(0.0, 1.0) as f32);
            }
            PartKind::ModeLight => {
                look = Some(if ship.flying {
                    &assets.flight
                } else {
                    &assets.hover
                });
            }
            PartKind::Boom => place.scale.x = ship.width_m(&values) as f32,
            PartKind::Curtain => {
                visible = ship.working;
                if visible {
                    // Der Boden fällt zu den Enden hin ab.
                    let width = ship.width_m(&values);
                    let sag = width * width / (8.0 * grid.radius());
                    let height = (altitude(ship, floor) + sag).max(0.1) as f32;
                    place = placed(
                        0.0,
                        -height * 0.5,
                        0.0,
                        Vec3::new(width as f32, height, CURTAIN_DEPTH_M),
                    );
                }
            }
            PartKind::Battery => {
                let level = charge_level(ship, &values) as f32;
                visible = level > 0.0;
                if visible {
                    place.scale.x = BATTERY_M * level;
                    place.translation.x = -BATTERY_M * 0.5 * (1.0 - level);
                }
                look = Some(if level <= LOW_ENERGY as f32 {
                    &assets.low
                } else {
                    &assets.hover
                });
            }
        }
        transform.set_if_neq(place);
        visibility.set_if_neq(if visible {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if let (Some(look), Some(mut material)) = (look, material)
            && material.0 != *look
        {
            material.0 = look.clone();
        }
    }
}

#[cfg(test)]
mod vehicle_supply_tests {
    use super::*;
    use crate::vehicles::fleet::vehicle_supply_tests::{
        clock, insert_building, point, values, vehicle,
    };
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn ship_only_works_in_hover_and_recharges_from_storage() {
        let b = values();
        let r = b.welt.radius_m as f64;
        let mut v = vehicle(VehicleKind::Raumschiff, point(r + HOVER_M, 0.0));
        v.intent.work = true;
        v.intent.fly = true;
        v.flying = true;
        v.pos = point(r + flight_altitude(&v, &b), 60.0);
        v.energy = 1.0;
        let id = v.id;
        let mut fleet = Fleet::default();
        fleet.all.insert(id, v);
        let mut buildings = Buildings::default();
        let store = BuildingId(1);
        insert_building(&mut buildings, 1, BuildKind::Speicher, point(r, 0.0));
        let mut power = PowerNetwork::default();
        power.stored_kwh.insert(store, 10.0);
        let mut world = World::new();
        world.insert_resource(b.clone());
        world.insert_resource(PlanetGrid::new(r, b.welt.hex_ziel_m2));
        world.insert_resource(clock());
        world.insert_resource(fleet);
        world.insert_resource(buildings);
        world.insert_resource(power);
        world.init_resource::<ShipTracks>();
        world.init_resource::<TickHits>();
        world.run_system_once(thaw_with_ships).unwrap();
        world.run_system_once(charge_ships).unwrap();
        assert!(world.resource::<TickHits>().0.is_empty());
        assert_eq!(world.resource::<Fleet>().all[&id].energy, 1.0);
        {
            let mut fleet = world.resource_mut::<Fleet>();
            let v = fleet.all.get_mut(&id).unwrap();
            v.pos = point(r + HOVER_M, 0.0);
            v.intent.fly = false;
            v.flying = false;
            v.energy = 0.0;
        }
        world.run_system_once(thaw_with_ships).unwrap();
        assert!(!world.resource::<Fleet>().all[&id].working);
        assert!(world.resource::<TickHits>().0.is_empty());
        world.run_system_once(charge_ships).unwrap();
        let charged = b.versorgung.ladeleistung_kw / 3600.0;
        assert_eq!(world.resource::<Fleet>().all[&id].energy, charged);
        assert_eq!(
            world.resource::<PowerNetwork>().stored_kwh[&store],
            10.0 - charged
        );
        // First hover tick starts its own track, not a lane from the flight.
        world.run_system_once(thaw_with_ships).unwrap();
        assert!(world.resource::<TickHits>().0.is_empty());
        {
            let mut fleet = world.resource_mut::<Fleet>();
            let v = fleet.all.get_mut(&id).unwrap();
            v.pos = point(r + HOVER_M, 10.0);
            v.speed = v.max_speed(&b);
        }
        world.run_system_once(thaw_with_ships).unwrap();
        let hits = &world.resource::<TickHits>().0;
        assert_eq!(hits.len(), 1);
        let HitShape::Lane { width_m, from, to } = hits[0].shape else {
            panic!("Schwebespur erwartet")
        };
        assert_eq!(width_m, b.fahrzeuge["raumschiff"].breite_m[0]);
        assert!(from.distance(to) * r <= 11.0);
        let energy = world.resource::<Fleet>().all[&id].energy;
        assert!(
            (energy - (charged - 2.0 * b.fahrzeuge["raumschiff"].verbrauch_kw.unwrap() / 3600.0))
                .abs()
                < 1e-9
        );
    }
}

#[cfg(test)]
mod volume_producer_tests {
    use super::*;
    use crate::vehicles::fleet::vehicle_supply_tests::{clock, values, vehicle};
    use bevy::ecs::system::RunSystemOnce;
    #[test]
    fn ship_only_offers_heat_for_actual_powered_hover_segment() {
        let b = values();
        let r = b.welt.radius_m as f64;
        let grid = PlanetGrid::new(r, b.welt.hex_ziel_m2);
        let ice = thermal::fixture_volume_ice(&b, &grid);
        let up = thermal::fixture_work_direction(&ice, &grid, 22.0);
        let heading = up.any_orthonormal_vector();
        let hover = ice
            .volume()
            .unwrap()
            .profile
            .strata
            .fahrwerk
            .vehicle(VehicleKind::Raumschiff)
            .abstand_m;
        let mut v = vehicle(VehicleKind::Raumschiff, up * (r + hover));
        v.forward = heading;
        v.energy = 10.0;
        v.intent.work = true;
        let id = v.id;
        let mut fleet = Fleet::default();
        fleet.all.insert(id, v);
        let half_need = b.fahrzeuge["raumschiff"].verbrauch_kw.unwrap() / 3600.0 * 0.5;
        let mut world = World::new();
        world.insert_resource(b);
        world.insert_resource(grid);
        world.insert_resource(ice);
        world.insert_resource(fleet);
        world.insert_resource(clock());
        world.init_resource::<ShipTracks>();
        world.init_resource::<TickHits>();
        world.run_system_once(thaw_with_ships).unwrap();
        assert!(
            world.resource::<TickHits>().0.is_empty(),
            "idle hovering does not heat a lane"
        );
        let start = world.resource::<ShipTracks>().0[&id].at;
        {
            let mut fleet = world.resource_mut::<Fleet>();
            let v = fleet.all.get_mut(&id).unwrap();
            v.pos = crate::tools::use_tool::travel(up, heading, 2.0, r) * (r + hover);
            v.energy = half_need;
        }
        world.run_system_once(thaw_with_ships).unwrap();
        let hits = &world.resource::<TickHits>().0;
        assert_eq!(hits.len(), 1);
        let HitShape::Lane { to, width_m, .. } = hits[0].shape else {
            panic!("lane")
        };
        let worked = arc_m(start, to, r);
        assert!(
            (worked - 1.0).abs() < 0.01,
            "half-powered segment: {worked}"
        );
        let v = world.resource::<IceWorld>().volume().unwrap();
        assert_eq!(
            hits[0].thermal,
            Some(thermal::vehicle_hit(&v.profile, "raumschiff", width_m * worked).unwrap())
        );
        assert_eq!(world.resource::<Fleet>().all[&id].energy, 0.0);
        {
            let mut fleet = world.resource_mut::<Fleet>();
            let v = fleet.all.get_mut(&id).unwrap();
            v.energy = 1.0;
            v.intent.fly = true;
            v.flying = true;
        }
        world.resource_mut::<TickHits>().0.clear();
        world.run_system_once(thaw_with_ships).unwrap();
        assert!(world.resource::<TickHits>().0.is_empty());
    }
}

#[cfg(test)]
mod volume_feedback_tests {
    use super::*;
    use crate::{
        economy::ledger::Ledger,
        planet::ice::IcePlugin,
        session::Replication,
        tools::thermal::{fixture_volume_ice, fixture_work_direction},
        vehicles::{
            fleet::vehicle_supply_tests::{clock, values, vehicle},
            terrain_contact::{VolumeContact, flight_floor},
        },
    };
    use bevy::ecs::system::RunSystemOnce;
    use std::time::Duration;

    #[test]
    fn e231_actual_ship_volume_feedback_is_cause_bound_transient_and_not_replayed() {
        let b = values();
        let r = b.welt.radius_m as f64;
        let grid = PlanetGrid::new(r, b.welt.hex_ziel_m2);
        let ice = fixture_volume_ice(&b, &grid);
        let up = fixture_work_direction(&ice, &grid, 22.0);
        let anchor = ice.volume().unwrap().relief.start_direction();
        let heading = up.cross(anchor).normalize();
        let contact = VolumeContact::new(&grid, Some(&ice)).unwrap();
        let spec = contact
            .profile()
            .strata
            .fahrwerk
            .vehicle(VehicleKind::Raumschiff);
        let floor = flight_floor(&contact, spec, up, heading).unwrap();
        // Controlled starting fixture only. Every measured displacement,
        // offered heat, material delta and payment comes through real systems.
        let mut ship = vehicle(VehicleKind::Raumschiff, up * (floor + spec.abstand_m));
        ship.forward = heading;
        ship.driver = Some(Driver::Player(PlayerId::GUEST));
        ship.speed = ship.max_speed(&b);
        ship.intent.throttle = 1.;
        ship.intent.work = true;
        ship.energy = 10.;
        let id = ship.id;
        let mut fleet = Fleet::default();
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: anchor * r,
                look: heading,
            },
        );
        players.join(
            PlayerId::GUEST,
            PlayerPose {
                pos: ship.pos,
                look: heading,
            },
        );
        players.get_mut(PlayerId::GUEST).unwrap().vehicle = Some(id);
        fleet.all.insert(id, ship);
        let other_pos = fixture_work_direction(&ice, &grid, -25.);
        let other_heat = thermal::pulse_hit(&b, &ice.volume().unwrap().profile, "atem").unwrap();
        let mut app = App::new();
        app.add_plugins(IcePlugin)
            .replicate_transient::<ShipVolumeNotices>("raumschiff_volumen_feedback")
            .init_resource::<ShipVolumeWindows>()
            .init_resource::<ShipVolumeCursor>()
            .init_resource::<TickHits>()
            .init_resource::<TickThaw>()
            .init_resource::<TickVolume>()
            .init_resource::<ShipTracks>()
            .init_resource::<Toasts>()
            .init_resource::<Ledger>()
            .insert_resource(SnapshotEpoch(1))
            .insert_resource(Role::Host)
            .insert_resource(LocalPlayer(PlayerId::HOST))
            .insert_resource(Time::<()>::default())
            .insert_resource(b.clone())
            .insert_resource(grid)
            .insert_resource(ice)
            .insert_resource(fleet)
            .insert_resource(players)
            .configure_sets(
                FixedUpdate,
                (
                    SimSet::Movement,
                    SimSet::Tools,
                    SimSet::Thaw,
                    SimSet::AfterThaw,
                    SimSet::Output,
                )
                    .chain(),
            )
            .add_systems(
                FixedUpdate,
                (
                    move_ships.in_set(SimSet::Movement),
                    thaw_with_ships.in_set(SimSet::Tools),
                    confirmed_ship_volume.in_set(SimSet::AfterThaw),
                    show_ship_volume.in_set(SimSet::Output),
                ),
            );
        let w = app.world_mut();
        // Install the round's initial floor before any live tick.
        w.run_system_once(confirmed_ship_volume).unwrap();
        w.run_system_once(show_ship_volume).unwrap();
        let mut expected = 0.;
        let mut other = 0.;
        let mut direct_ticks = 0;
        for i in 0..45 {
            w.resource_mut::<TickHits>().0.clear();
            *w.resource_mut::<TickVolume>() = TickVolume::default();
            w.resource_mut::<TickThaw>().0.clear();
            if i == 0 || i == 12 {
                // Independent real checked thermal pulse is not the measured
                // ship's material. E97/E101 book it in the same ordinary tick.
                let offset = if i == 0 { 0. } else { 0.5 };
                let center = crate::tools::use_tool::travel(
                    other_pos,
                    other_pos.any_orthonormal_vector(),
                    offset,
                    r,
                );
                w.resource_mut::<TickHits>().0.push(SurfaceHit {
                    cause: Cause::Player(PlayerId::HOST),
                    shape: HitShape::Disc {
                        center,
                        radius_m: 0.12,
                    },
                    thermal: Some(other_heat),
                    max_area_m2: None,
                });
            }
            w.resource_mut::<Time>()
                .advance_by(Duration::from_secs_f64(1. / 30.));
            w.run_schedule(FixedUpdate);
            let tick = w.resource::<TickVolume>();
            let own = tick
                .deltas
                .iter()
                .filter(|d| d.cause == Cause::Vehicle(id))
                .map(|d| {
                    MaterialId::ALL
                        .into_iter()
                        .map(|m| d.direct_m3(m))
                        .sum::<f64>()
                })
                .sum::<f64>();
            expected += own;
            if own > 0. {
                direct_ticks += 1;
            }
            other += tick
                .deltas
                .iter()
                .filter(|d| d.cause == Cause::Player(PlayerId::HOST))
                .map(|d| {
                    MaterialId::ALL
                        .into_iter()
                        .map(|m| d.direct_m3(m))
                        .sum::<f64>()
                })
                .sum::<f64>();
            assert!(
                w.resource::<TickThaw>().0.iter().all(|d| d.direct_m2 == 0.),
                "real volume bridge never supplies legacy direct area"
            );
            if i == 0 {
                assert!(w.resource::<ShipVolumeNotices>().0.is_empty());
            }
            if !w.resource::<ShipVolumeNotices>().0.is_empty() {
                break;
            }
        }
        let notice = *w
            .resource::<ShipVolumeNotices>()
            .0
            .get(&PlayerId::GUEST)
            .expect("actual working guest ship confirmed one-second direct volume");
        assert_eq!(notice.vehicle, id);
        assert!(direct_ticks > 0 && expected > 0. && other > 0.);
        assert!(
            (notice.direct_m3 - expected).abs() < 1e-8 * expected.max(1.),
            "ship volume must equal only actual own per-material receipts: {notice:?} expected {expected}"
        );
        assert!(
            !w.resource::<ShipVolumeNotices>()
                .0
                .contains_key(&PlayerId::HOST)
        );
        assert!(
            w.resource::<Toasts>().0.is_empty(),
            "other driver never receives guest's notification"
        );
        assert!(w.resource::<Ledger>().earned > 0.);
        let cash = w.resource::<Ledger>().money;
        let snapshots = Replication::encode_all(w);
        assert!(
            snapshots
                .iter()
                .any(|blob| blob.key == "raumschiff_volumen_feedback")
        );
        assert!(
            Replication::encode_persistent(w)
                .iter()
                .all(|blob| blob.key != "raumschiff_volumen_feedback")
        );
        w.run_system_once(confirmed_ship_volume).unwrap();
        assert_eq!(
            w.resource::<ShipVolumeNotices>().0[&PlayerId::GUEST],
            notice
        );
        assert_eq!(
            w.resource::<Ledger>().money,
            cash,
            "presentational feedback must not book another cent"
        );

        // Actual transient serialization/install, using a local guest cursor;
        // no simulated TCP/visual pass. The production E103 transport uses
        // these registry methods for snapshot/delta and the same epoch guard.
        let mut guest = App::new();
        guest
            .replicate_transient::<ShipVolumeNotices>("raumschiff_volumen_feedback")
            .init_resource::<ShipVolumeCursor>()
            .init_resource::<Toasts>()
            .insert_resource(LocalPlayer(PlayerId::GUEST))
            .insert_resource(SnapshotEpoch(1));
        let grid = PlanetGrid::new(r, b.welt.hex_ziel_m2);
        guest.insert_resource(fixture_volume_ice(&b, &grid));
        let g = guest.world_mut();
        g.run_system_once(show_ship_volume).unwrap(); // initial empty baseline
        Replication::apply(g, &snapshots).unwrap();
        g.run_system_once(show_ship_volume).unwrap();
        assert_eq!(g.resource::<Toasts>().0, vec![ship_volume_text(notice)]);
        g.run_system_once(show_ship_volume).unwrap();
        assert_eq!(g.resource::<Toasts>().0.len(), 1);
        g.resource_mut::<Toasts>().0.clear();
        // Same result as part of a freshly installed full rejoin snapshot.
        let mut staging = Replication::prepare_all(g, &snapshots).unwrap();
        Replication::install_prepared(g, &mut staging);
        g.resource_mut::<SnapshotEpoch>().0 = 2;
        g.run_system_once(show_ship_volume).unwrap();
        g.run_system_once(show_ship_volume).unwrap();
        assert!(
            g.resource::<Toasts>().0.is_empty(),
            "historical rejoin result must not replay"
        );
        println!(
            "E231 confirmed ship id={} receipt={} own_direct_m3={:.9} other_direct_m3={other:.9} positive_ticks={direct_ticks} actual_seconds={:.6} ephemeral_guest_once=true rejoin_silent=true ledger_unchanged=true",
            id.0, notice.receipt_seq, notice.direct_m3, notice.seconds
        );
    }

    #[test]
    fn e231_legacy_breath_feedback_keeps_actual_area_contract() {
        let b = values();
        let r = b.welt.radius_m as f64;
        let grid = PlanetGrid::new(r, b.welt.hex_ziel_m2);
        let dir = grid.center(HexId(0));
        let mut ice = IceWorld::new(&grid, b.welt.abschluss_prozent);
        let hit = SurfaceHit {
            cause: Cause::Vehicle(VehicleId(0)),
            shape: HitShape::Disc {
                center: dir,
                radius_m: 0.35,
            },
            thermal: None,
            max_area_m2: None,
        };
        let thaw = ice.apply(&grid, &[hit]);
        assert!(thaw.iter().any(|d| d.direct_m2 > 0.));
        let actual_area = thaw.iter().map(|d| d.direct_m2).sum::<f64>();
        let breath = &b.werkzeuge["atem"];
        let expected =
            (actual_area / (breath.m2_pro_s.unwrap() * breath.intervall_s.unwrap())).round() as u64;
        let mut ship = vehicle(VehicleKind::Raumschiff, dir * (r + HOVER_M));
        ship.speed = ship.max_speed(&b);
        ship.working = true;
        let mut fleet = Fleet::default();
        fleet.all.insert(ship.id, ship);
        let mut w = World::new();
        w.insert_resource(b);
        w.insert_resource(ice);
        w.insert_resource(fleet);
        w.insert_resource(TickThaw(thaw));
        w.insert_resource(clock());
        w.insert_resource(LocalPlayer(PlayerId::HOST));
        w.init_resource::<BreathCount>();
        w.init_resource::<Toasts>();
        w.run_system_once(count_breaths).unwrap();
        w.run_system_once(count_breaths).unwrap();
        assert_eq!(
            w.resource::<Toasts>().0,
            vec![format!("Das waren {} Atemzüge", grouped(expected))]
        );
    }
}
