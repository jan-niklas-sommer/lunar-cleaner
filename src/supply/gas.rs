//! Gasfelder, Leitungen und Tanken.
//!
//! Ein Netz ist ein Gasanschluss samt allen Leitungen, die (auch über andere
//! Leitungen) an ihm hängen. Getankt wird am Anschluss und an jedem Leitungsende.

use crate::session::types::*;
use bevy::{
    light::NotShadowCaster,
    math::{DVec2, DVec3},
    prelude::*,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet};

use super::placement::Buildings;
use crate::{
    balancing::Balancing,
    game::round::spawn_pose,
    input::Toasts,
    models::{registry::ModelFallback, supply::gas_field_slot},
    noise::{Rng, hash_u32},
    planet::{grid::PlanetGrid, ice::IceWorld},
    session::{
        GameState, ReplicateAppExt, RoundInfo, RoundSetup, SimSet, TickThaw, TickVolume,
        is_authority,
    },
    world_origin::AbsolutePosition,
};

/// Vorläufig, gewünscht als `versorgung.startquelle_abstand_m = [30.0, 60.0]`.
const STARTQUELLE_ABSTAND_M: [f64; 2] = [30.0, 60.0];
/// Vorläufig, gewünscht als `versorgung.gasfeld_randabstand_m`.
const GASFELD_RANDABSTAND_M: f64 = 10.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GasField {
    pub id: GasFieldId,
    pub hex: HexId,
    pub pos: DVec3,
    /// Startquelle oder freigeschmolzen
    pub revealed: bool,
}

/// Repliziert als "gas".
#[derive(Resource, Clone, Debug, Default)]
pub struct GasNetwork {
    /// Zuerst die Startquelle, danach nach `hex` sortiert; Index = ID.
    pub fields: Vec<GasField>,
    delivered: Delivered,
    // The positional legacy wire remains exactly fields + delivered. New
    // finite mode persists in a separately validated optional sidecar.
    finite: Option<super::gas_pulse::FiniteGasReserve>,
}
#[derive(Serialize)]
struct LegacyGasRef<'a> {
    fields: &'a [GasField],
    delivered: &'a Delivered,
}
#[derive(Deserialize)]
struct LegacyGasOwned {
    fields: Vec<GasField>,
    delivered: Delivered,
}
impl Serialize for GasNetwork {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        LegacyGasRef {
            fields: &self.fields,
            delivered: &self.delivered,
        }
        .serialize(s)
    }
}
impl<'de> Deserialize<'de> for GasNetwork {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let old = LegacyGasOwned::deserialize(d)?;
        Ok(Self {
            fields: old.fields,
            delivered: old.delivered,
            finite: None,
        })
    }
}

/// Liter, die jeder Anschluss in diesem Tick schon geliefert hat. Nur für den
/// Host von Bedeutung und deshalb leer übertragen.
#[derive(Clone, Debug, Default)]
struct Delivered(BTreeMap<BuildingId, f64>, BTreeSet<BuildingId>);

/// Tatsächlich durchströmte Bauten im letzten Host-Tick, nur für Darstellung.
#[derive(Resource, Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GasFlow(pub BTreeSet<BuildingId>);

impl Serialize for Delivered {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_unit()
    }
}

impl<'de> Deserialize<'de> for Delivered {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        <()>::deserialize(deserializer).map(|()| Self::default())
    }
}

/// A reachable valid tap and the amount that its shared source can deliver.
/// The tap is not a second budget, even if several pipeline ends overlap.
#[derive(Clone, Copy)]
struct TapOffer {
    source: BuildingId,
    tap: BuildingId,
    position: DVec3,
    distance: f64,
    amount: f64,
}

/// Exact actual delivery from the selected existing source/tap. E136
/// presentation consumes this receipt only, not a second topology query.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GasDeliveryReceipt {
    pub source: BuildingId,
    pub tap: BuildingId,
    pub position: DVec3,
    pub delivered_l: f64,
}

impl GasNetwork {
    pub fn finite_reserve(&self) -> Option<&super::gas_pulse::FiniteGasReserve> {
        self.finite.as_ref()
    }
    pub(crate) fn install_fresh_finite(
        &mut self,
        role: crate::session::Role,
        mode: &crate::session::mode::ModeRecord,
        world: &crate::planet::volume_round::VolumeRound,
        grid: &PlanetGrid,
        policy: super::gas_pulse::GasReservePolicy,
    ) -> Result<(), String> {
        if self.finite.is_some() || !self.delivered.0.is_empty() {
            return Err("E204 cannot refill existing finite/delivered source".into());
        }
        let prepared = super::gas_pulse::FiniteGasReserve::fresh(
            role,
            mode,
            world,
            grid,
            &self.fields,
            policy,
        )?;
        self.finite = Some(prepared);
        Ok(())
    }
    pub(crate) fn restore_finite(
        &mut self,
        mode: &crate::session::mode::ModeRecord,
        world: &crate::planet::volume_round::VolumeRound,
        grid: &PlanetGrid,
        expected: Option<&super::gas_pulse::GasReservePolicy>,
        bytes: Option<&[u8]>,
    ) -> Result<(), String> {
        // Supply the authoritative detached frozen profile, not a local TOML
        // reread or the reserve's own claimed policy. Existing old worlds
        // must never silently receive stock or lose a configured finite ledger.
        if let Some(policy) = expected {
            policy.validate()?;
        }
        let expected = expected.filter(|p| p.enabled);
        let next = bytes
            .map(|b| super::gas_pulse::FiniteGasReserve::decode(b, mode, world, grid, &self.fields))
            .transpose()?;
        if next.as_ref().map(|state| state.policy()) != expected {
            return Err("E204 missing reserve or frozen policy mismatch".into());
        }
        if let Some(old) = self.finite.as_ref() {
            next.as_ref()
                .ok_or("E204 cannot discard active finite reserve")?
                .extends(old)?;
        }
        self.finite = next;
        Ok(())
    }
    fn source_field<'a>(
        &'a self,
        buildings: &Buildings,
        source: BuildingId,
    ) -> Option<&'a GasField> {
        let BuildKind::Gasanschluss { field } = buildings.all.get(&source)?.kind else {
            return None;
        };
        self.fields
            .get(field.0 as usize)
            .filter(|f| f.id == field && f.revealed)
    }
    /// Liefert tatsächlich getankte Liter für ein Fahrzeug bei `pos` in diesem
    /// Tick. Ein Anschluss je Anfrage: zuerst größte lieferfähige Menge, dann
    /// kürzeste Distanz, dann ältere Zapfstelle. Durchfluss je Netz und Tick
    /// begrenzt; weitere Verbraucher sehen erst das tatsächlich Restbudget.
    ///
    /// Ändert nur das nicht übertragene Tickbudget. Mit
    /// `gas.bypass_change_detection().request(..)` aufrufen, sonst wird das
    /// ganze Netz in jedem Tick unnötig gesendet.
    pub fn request(
        &mut self,
        buildings: &Buildings,
        values: &Balancing,
        pos: DVec3,
        wanted_l: f64,
        dt: f64,
    ) -> f64 {
        self.request_at(buildings, values, pos, wanted_l, dt, false)
    }
    pub(crate) fn request_at(
        &mut self,
        buildings: &Buildings,
        values: &Balancing,
        pos: DVec3,
        wanted_l: f64,
        dt: f64,
        actual_ground: bool,
    ) -> f64 {
        self.request_at_receipt(buildings, values, pos, wanted_l, dt, actual_ground)
            .map_or(0., |r| r.delivered_l)
    }

    pub(crate) fn request_at_receipt(
        &mut self,
        buildings: &Buildings,
        values: &Balancing,
        pos: DVec3,
        wanted_l: f64,
        dt: f64,
        actual_ground: bool,
    ) -> Option<GasDeliveryReceipt> {
        let rate = values.versorgung.gas_l_pro_s;
        let radius = values.versorgung.versorgungsradius_m;
        let budget = rate * dt;
        if !wanted_l.is_finite()
            || wanted_l <= 0.0
            || !dt.is_finite()
            || dt <= 0.0
            || !rate.is_finite()
            || rate <= 0.0
            || !budget.is_finite()
            || budget <= 0.0
            || !radius.is_finite()
            || radius < 0.0
        {
            return None;
        }
        // Evaluate each root's real remaining tick budget *before* selecting
        // the tap. One request is supplied by one real source, as before.
        let Some(offer) = self.best_tap(buildings, pos, radius, actual_ground, |source| {
            let used = self.delivered.0.get(&source).copied().unwrap_or(0.0);
            if !used.is_finite() || used < 0.0 {
                return 0.0;
            }
            let amount = wanted_l.min((budget - used).max(0.0));
            let amount = if let Some(reserve) = self.finite.as_ref() {
                self.source_field(buildings, source)
                    .map_or(0., |field| reserve.available_tank_l(field, amount))
            } else {
                amount
            };
            // Do not credit a sub-representable transfer that cannot actually
            // advance the budget. A different valid source may still supply it.
            if used + amount > used { amount } else { 0.0 }
        }) else {
            return None;
        };
        let amount = if self.finite.is_some() {
            let field = self.source_field(buildings, offer.source).cloned()?;
            let used = self.delivered.0.get(&offer.source).copied().unwrap_or(0.);
            let available = wanted_l.min((budget - used).max(0.));
            let units = self
                .finite
                .as_ref()
                .unwrap()
                .available_tank_units(&field, available);
            let actual = super::gas_pulse::FiniteGasReserve::tank_l(units);
            if actual <= 0. || used + actual <= used {
                return None;
            }
            // Same exact representable amount used for the real shared
            // stock, throughput counter, receipt and receiving consumer.
            self.finite
                .as_mut()
                .unwrap()
                .debit_tank_units(&field, units)?
        } else {
            offer.amount
        };
        if amount <= 0. {
            return None;
        }
        let used = self.delivered.0.entry(offer.source).or_default();
        *used = (*used + amount).min(budget);
        // Der Verbraucher bestimmt die tatsächlich benutzte Zapfstelle.
        // Alle Segmente bis zur Quelle markieren; keine Anzeige bei Nullfluss.
        let mut id = offer.tap;
        for _ in 0..buildings.all.len() {
            self.delivered.1.insert(id);
            match buildings.all.get(&id).map(|building| building.kind) {
                Some(BuildKind::Pipeline { from }) => id = from,
                _ => break,
            }
        }
        Some(GasDeliveryReceipt {
            source: offer.source,
            tap: offer.tap,
            position: offer.position,
            delivered_l: amount,
        })
    }

    /// Ob bei `pos` innerhalb von `radius` Metern getankt werden kann.
    pub fn has_supply(
        &self,
        buildings: &Buildings,
        values: &Balancing,
        pos: DVec3,
        radius: f64,
    ) -> bool {
        values.versorgung.gas_l_pro_s.is_finite()
            && values.versorgung.gas_l_pro_s > 0.0
            && self.tap(buildings, pos, radius).is_some()
    }

    /// Nächste versorgte Zapfstelle innerhalb von `radius` Metern Bodenabstand.
    pub fn nearest_tap(&self, buildings: &Buildings, pos: DVec3, radius: f64) -> Option<DVec3> {
        self.tap(buildings, pos, radius).map(|(_, _, tap)| tap)
    }

    /// Speisender Anschluss und Ort der nächsten Zapfstelle.
    fn tap(
        &self,
        buildings: &Buildings,
        pos: DVec3,
        radius: f64,
    ) -> Option<(BuildingId, BuildingId, DVec3)> {
        self.tap_at(buildings, pos, radius, false)
    }
    fn tap_at(
        &self,
        buildings: &Buildings,
        pos: DVec3,
        radius: f64,
        actual_ground: bool,
    ) -> Option<(BuildingId, BuildingId, DVec3)> {
        // Geometric/topological inquiry stays independent of the momentary
        // budget; callers finding a tap are not claiming a transfer.
        self.best_tap(buildings, pos, radius, actual_ground, |source| {
            self.finite.as_ref().map_or(1., |reserve| {
                self.source_field(buildings, source)
                    .map_or(0., |field| reserve.available_tank_l(field, 1.))
            })
        })
        .map(|offer| (offer.source, offer.tap, offer.position))
    }

    fn best_tap(
        &self,
        buildings: &Buildings,
        pos: DVec3,
        radius: f64,
        actual_ground: bool,
        attainable: impl Fn(BuildingId) -> f64,
    ) -> Option<TapOffer> {
        // Unbegrenzte Suche für Helfer ist erlaubt, NaN und der Ursprung nicht.
        if radius.is_nan() || radius < 0.0 || !pos.is_finite() {
            return None;
        }
        let direction = pos.try_normalize()?;
        buildings
            .all
            .values()
            .filter_map(|building| {
                if !matches!(
                    building.kind,
                    BuildKind::Gasanschluss { .. } | BuildKind::Pipeline { .. }
                ) || building.pos.try_normalize().is_none()
                {
                    return None;
                }
                let distance = if actual_ground {
                    building.pos.distance(pos)
                } else {
                    ground_distance(building.pos, direction)
                };
                if !distance.is_finite() || distance > radius {
                    return None;
                }
                let source = self.source(buildings, building.id)?;
                let amount = attainable(source);
                (amount.is_finite() && amount > 0.0).then_some(TapOffer {
                    source,
                    tap: building.id,
                    position: building.pos,
                    distance,
                    amount,
                })
            })
            .max_by(|a, b| {
                // Descending deliverable amount, ascending distance, ascending
                // stable tap ID. Exact distance ties do not depend on insertion order.
                a.amount
                    .total_cmp(&b.amount)
                    .then_with(|| b.distance.total_cmp(&a.distance))
                    .then_with(|| b.tap.cmp(&a.tap))
            })
    }

    /// Folgt der Leitung bis zum Anschluss auf einem aufgedeckten Feld.
    pub(crate) fn source(&self, buildings: &Buildings, mut id: BuildingId) -> Option<BuildingId> {
        // Eine Kette ohne Zyklus besucht jeden Bau höchstens einmal.
        for _ in 0..buildings.all.len() {
            match buildings.all.get(&id)?.kind {
                BuildKind::Pipeline { from } => id = from,
                BuildKind::Gasanschluss { field } => {
                    return self
                        .fields
                        .get(field.0 as usize)
                        .is_some_and(|f| f.id == field && f.revealed)
                        .then_some(id);
                }
                _ => return None,
            }
        }
        None
    }
}

/// Bogenlänge am Boden, `on_ground` gibt den Radius vor.
fn ground_distance(on_ground: DVec3, pos: DVec3) -> f64 {
    on_ground.cross(pos).length().atan2(on_ground.dot(pos)) * on_ground.length()
}

pub struct GasPlugin;

impl Plugin for GasPlugin {
    fn build(&self, app: &mut App) {
        app.replicate::<GasNetwork>("gas")
            .replicate_transient::<GasFlow>("gasfluss")
            .init_resource::<KnownFields>()
            .init_resource::<ViewDirty>()
            .add_systems(Startup, create_view_assets)
            .add_systems(
                RoundSetup,
                (
                    place_fields.after(crate::game::home_base::setup_base),
                    forget_known_fields,
                ),
            )
            .add_systems(
                FixedUpdate,
                (
                    reset_budget
                        .after(SimSet::Movement)
                        .before(SimSet::Systems)
                        .run_if(in_state(GameState::Playing).and_then(is_authority)),
                    reveal_fields.in_set(SimSet::AfterThaw),
                    publish_flows.in_set(SimSet::AfterThaw),
                ),
            )
            .add_systems(OnEnter(GameState::Playing), mark_view_dirty)
            .add_systems(
                Update,
                (announce_finds, sync_views, pulse_fields).run_if(in_state(GameState::Playing)),
            );
    }
}

/// Startquelle nahe dem Startplatz, dazu ausgewürfelte Felder unter dem Eis.
pub(crate) fn place_fields(
    grid: Res<PlanetGrid>,
    values: Res<Balancing>,
    round: Res<RoundInfo>,
    base: Option<Res<crate::game::home_base::HomeBase>>,
    mut gas: ResMut<GasNetwork>,
) {
    let seed = hash_u32(round.seed as u32) ^ hash_u32((round.seed >> 32) as u32 ^ 0x6A5F_E1D0);

    let mut rng = Rng::new(seed);
    let spawn = base.as_ref().filter(|b| b.enabled).map_or_else(
        || spawn_pose(&grid, PlayerId::HOST).pos.normalize(),
        |b| b.anchor,
    );
    let east = spawn.any_orthonormal_vector();
    let north = spawn.cross(east);
    let (sin, cos) = (rng.next_f32() as f64 * std::f64::consts::TAU).sin_cos();
    let [near, far] = STARTQUELLE_ABSTAND_M;
    let angle = ((near + (far - near) * rng.next_f32() as f64) / grid.radius()).min(1.0);
    let dir = (spawn * angle.cos() + (east * cos + north * sin) * angle.sin()).normalize();
    let start_hex = grid.hex_at(dir);

    let mut fields = vec![GasField {
        id: GasFieldId(0),
        hex: start_hex,
        pos: dir * grid.radius(),
        revealed: true,
    }];
    for hex in grid.ids().filter(|&hex| hex != start_hex) {
        // Eigener Zufallsstrom je Hex.
        let mut rng = Rng::new(hash_u32(seed ^ hash_u32(hex.0.wrapping_add(1))));
        if rng.next_f32() as f64 >= values.welt.gasfeld_chance_pro_hex {
            continue;
        }
        let pos = (0..24)
            .map(|_| grid.from_local(hex, random_point(&grid, hex, &mut rng)) * grid.radius())
            .find(|pos| {
                base.as_ref()
                    .is_none_or(|b| !b.reserves_surface(*pos, values.versorgung.bauabstand_m))
            });
        let Some(pos) = pos else {
            continue;
        };
        fields.push(GasField {
            id: GasFieldId(fields.len() as u32),
            hex,
            pos,
            revealed: false,
        });
    }
    gas.fields = fields;
    gas.finite = None;
    gas.delivered.0.clear();
    gas.delivered.1.clear();
}

/// Fresh volume round only (after VolumeRound installation; before the
/// first snapshot). The initial source is a known location, not a free tap.
/// Keep its deterministic azimuth but select a usable starter bed when the
/// configured flat starter corridor covers the normal source distance.
pub(crate) fn prepare_new_volume_fields(world: &mut World) {
    let candidate = {
        let Some(gas) = world.get_resource::<GasNetwork>() else {
            return;
        };
        let Some(field) = gas.fields.first() else {
            return;
        };
        let Some(ice) = world.get_resource::<IceWorld>() else {
            return;
        };
        let Some(volume) = ice.volume() else {
            return;
        };
        let Some(grid) = world.get_resource::<PlanetGrid>() else {
            return;
        };
        let start = volume.relief.start_direction();
        let dir = field.pos.normalize();
        let max = volume.relief.start_radius_m() - 3.0;
        let distance = super::placement::surface_distance(start, dir, grid.radius());
        let dir = if max >= STARTQUELLE_ABSTAND_M[0] && distance > max {
            super::placement::great_circle(start, dir, max / distance)
        } else {
            dir
        };
        let Ok(at) = volume.sample(grid, dir) else {
            return;
        };
        (
            grid.hex_at(dir),
            dir * at.outer_radius_m,
            at.remaining_m <= 0.0,
        )
    };
    if let Some(field) = world.resource_mut::<GasNetwork>().fields.first_mut() {
        (field.hex, field.pos, field.revealed) = candidate;
    }
}

/// Zufälliger Punkt im Feld (lokale Meter) mit Abstand zum Rand.
fn random_point(grid: &PlanetGrid, hex: HexId, rng: &mut Rng) -> DVec2 {
    let corners: Vec<DVec2> = grid
        .corners(hex)
        .iter()
        .map(|&corner| grid.to_local(hex, corner))
        .collect();
    let edge = |i: usize| (corners[i], corners[(i + 1) % corners.len()]);
    let inner_radius = (0..corners.len())
        .map(|i| {
            let (a, b) = edge(i);
            a.perp_dot(b).abs() / a.distance(b)
        })
        .fold(f64::MAX, f64::min);
    let scale = (1.0 - GASFELD_RANDABSTAND_M / inner_radius).max(0.0);

    // Gleichverteilt in einem der fast gleich großen Dreiecke um das Zentrum.
    let side = (rng.next_f32() * corners.len() as f32) as usize % corners.len();
    let (a, b) = edge(side);
    let (mut u, mut v) = (rng.next_f32() as f64, rng.next_f32() as f64);
    if u + v > 1.0 {
        (u, v) = (1.0 - u, 1.0 - v);
    }
    (a * u + b * v) * scale
}

fn reset_budget(mut gas: ResMut<GasNetwork>) {
    let delivered = &mut gas.bypass_change_detection().delivered;
    delivered.0.clear();
    delivered.1.clear();
}

fn publish_flows(gas: Res<GasNetwork>, mut flow: ResMut<GasFlow>) {
    if flow.0 != gas.delivered.1 {
        flow.0.clone_from(&gas.delivered.1);
    }
}

fn reveal_fields(
    thaw: Res<TickThaw>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    mut gas: ResMut<GasNetwork>,
    volume_tick: Option<Res<TickVolume>>,
) {
    if let Some(volume) = ice.volume() {
        // Partial excavation emits TickVolume even when the field is still
        // almost entirely icy; surface TickThaw is only the closure bridge.
        let Some(tick) = volume_tick else {
            return;
        };
        let affected: BTreeSet<_> = tick.deltas.iter().map(|d| d.hex).collect();
        if affected.is_empty() {
            return;
        }
        let mut updates = Vec::new();
        let mut inspect = |index: usize, field: &GasField| {
            if field.revealed || !affected.contains(&field.hex) {
                return;
            }
            let dir = field.pos.normalize();
            if let Ok(at) = volume.sample(&grid, dir) {
                // The known starter marker follows the real column top until
                // it exposes ground. Other unknown fields remain concealed.
                let clear = at.remaining_m <= 0.0;
                if clear || field.id == GasFieldId(0) {
                    let pos = dir * at.outer_radius_m;
                    if clear || pos.distance(field.pos) > 1e-8 {
                        updates.push((index, pos, clear));
                    }
                }
            }
        };
        if let Some(field) = gas.fields.first() {
            inspect(0, field);
        }
        if let Some(others) = gas.fields.get(1..) {
            for id in &affected {
                if let Ok(i) = others.binary_search_by_key(id, |f| f.hex) {
                    inspect(i + 1, &others[i]);
                }
            }
        }
        for (index, pos, clear) in updates {
            let field = &mut gas.fields[index];
            field.pos = pos;
            field.revealed = clear;
        }
        return;
    }
    for delta in &thaw.0 {
        // Die Startquelle an Stelle 0 ist immer aufgedeckt.
        let Some(others) = gas.fields.get(1..) else {
            return;
        };
        let Ok(index) = others.binary_search_by_key(&delta.hex, |field| field.hex) else {
            continue;
        };
        let field = &others[index];
        if !field.revealed && !ice.is_ice(&grid, field.pos.normalize()) {
            gas.fields[index + 1].revealed = true;
        }
    }
}

/// Bereits gemeldete Felder. `None` bis zum ersten Bild der Runde: Was dann
/// aufgedeckt ist (Startquelle, Snapshot), gilt als bekannt.
#[derive(Resource, Default)]
struct KnownFields(Option<BTreeSet<GasFieldId>>);

fn forget_known_fields(mut known: ResMut<KnownFields>) {
    known.0 = None;
}

fn announce_finds(
    gas: Res<GasNetwork>,
    mut known: ResMut<KnownFields>,
    mut toasts: ResMut<Toasts>,
) {
    if known.0.is_some() && !gas.is_changed() {
        return;
    }
    let revealed = gas.fields.iter().filter(|f| f.revealed).map(|f| f.id);
    match &mut known.0 {
        None => known.0 = Some(revealed.collect()),
        Some(known) => match revealed.filter(|&id| known.insert(id)).count() {
            0 => {}
            1 => toasts.0.push("Gasfeld entdeckt".into()),
            n => toasts.0.push(format!("{n} Gasfelder entdeckt")),
        },
    }
}

const FIELD_COLOR: Color = Color::srgb(0.25, 1.0, 0.35);
const FIELD_RADIUS_M: f32 = 5.0;
const COLUMN_RADIUS_M: f32 = 0.5;
const COLUMN_HEIGHT_M: f32 = 18.0;
/// Knapp über dem Boden gegen Flimmern
const LIFT_M: f64 = 0.08;

#[derive(Resource)]
struct ViewAssets {
    disc: Handle<Mesh>,
    column: Handle<Mesh>,
    /// Außenradius 1, auf den Versorgungsradius skaliert
    ring: Handle<Mesh>,
    field_material: Handle<StandardMaterial>,
    ring_material: Handle<StandardMaterial>,
}

/// Nach dem Betreten von `Playing` einmal neu aufbauen, auch ohne Änderung.
#[derive(Resource, Default)]
struct ViewDirty(bool);

fn mark_view_dirty(mut dirty: ResMut<ViewDirty>) {
    dirty.0 = true;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum ViewKey {
    /// Mit Säule, solange kein Anschluss darauf steht
    Field {
        id: GasFieldId,
        column: bool,
    },
    Tap(BuildingId),
}

#[derive(Component)]
struct GasView {
    key: ViewKey,
    pos: DVec3,
}

fn create_view_assets(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut material = |alpha: f32| {
        materials.add(StandardMaterial {
            base_color: FIELD_COLOR.with_alpha(alpha),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            cull_mode: None,
            ..default()
        })
    };
    commands.insert_resource(ViewAssets {
        field_material: material(0.5),
        ring_material: material(0.25),
        disc: meshes.add(Circle::new(FIELD_RADIUS_M)),
        column: meshes.add(Cylinder::new(COLUMN_RADIUS_M, COLUMN_HEIGHT_M)),
        ring: meshes.add(Annulus::new(0.985, 1.0).mesh().resolution(96)),
    });
}

/// Gleicht Flecken und Zapfstellenringe mit dem replizierten Stand ab.
fn sync_views(
    mut commands: Commands,
    gas: Res<GasNetwork>,
    buildings: Res<Buildings>,
    values: Res<Balancing>,
    assets: Res<ViewAssets>,
    mut dirty: ResMut<ViewDirty>,
    views: Query<(Entity, &GasView)>,
) {
    if !(dirty.0 || gas.is_changed() || buildings.is_changed()) {
        return;
    }
    dirty.0 = false;

    let mut connected = BTreeSet::new();
    let mut wanted = BTreeMap::new();
    for building in buildings.all.values() {
        if let BuildKind::Gasanschluss { field } = building.kind {
            connected.insert(field);
        }
        if gas.source(&buildings, building.id).is_some() {
            wanted.insert(ViewKey::Tap(building.id), building.pos);
        }
    }
    for field in gas
        .fields
        .iter()
        .filter(|f| f.revealed || f.id == GasFieldId(0))
    {
        let key = ViewKey::Field {
            id: field.id,
            column: !connected.contains(&field.id),
        };
        wanted.insert(key, field.pos);
    }

    for (entity, view) in &views {
        if wanted.get(&view.key) == Some(&view.pos) {
            wanted.remove(&view.key);
        } else {
            commands.entity(entity).despawn();
        }
    }
    for (key, pos) in wanted {
        let up = pos.normalize();
        let rotation = Quat::from_rotation_arc(Vec3::Z, up.as_vec3().normalize());
        let mut view = commands.spawn((
            GasView { key, pos },
            NotShadowCaster,
            DespawnOnExit(GameState::Playing),
        ));
        match key {
            ViewKey::Field { column, .. } => {
                let ground_rotation = Quat::from_rotation_arc(Vec3::Y, up.as_vec3().normalize());
                view.insert((
                    AbsolutePosition(pos + up * LIFT_M),
                    Transform::from_rotation(ground_rotation),
                    gas_field_slot(),
                    Visibility::Inherited,
                ));
                view.with_child((
                    ModelFallback,
                    Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
                    Mesh3d(assets.disc.clone()),
                    MeshMaterial3d(assets.field_material.clone()),
                ));
                if column {
                    view.with_child((
                        Transform::from_xyz(0.0, COLUMN_HEIGHT_M / 2.0, 0.0),
                        Mesh3d(assets.column.clone()),
                        MeshMaterial3d(assets.field_material.clone()),
                        NotShadowCaster,
                    ));
                }
            }
            ViewKey::Tap(_) => {
                // Der Ring liegt als Breitenkreis auf der Kugel, nicht in der Tangentialebene.
                let planet = pos.length();
                let (sin, cos) = (values.versorgung.versorgungsradius_m / planet).sin_cos();
                view.insert((
                    AbsolutePosition(up * (planet * cos + LIFT_M)),
                    Transform::from_rotation(rotation)
                        .with_scale(Vec3::splat((planet * sin) as f32)),
                    Mesh3d(assets.ring.clone()),
                    MeshMaterial3d(assets.ring_material.clone()),
                ));
            }
        }
    }
}

/// Alle Felder teilen ein Material, daher kostet das Pulsieren je Feld nichts.
fn pulse_fields(
    time: Res<Time>,
    assets: Res<ViewAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    if let Some(mut material) = materials.get_mut(&assets.field_material) {
        let wave = 0.5 + 0.5 * (time.elapsed_secs() * 2.5).sin();
        material.base_color = FIELD_COLOR.with_alpha(0.3 + 0.4 * wave);
    }
}

#[cfg(test)]
mod vehicle_supply_tests {
    use super::*;
    use crate::vehicles::fleet::vehicle_supply_tests::{gas_at, insert_building, point, values};
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn gas_chain_shares_budget_independent_fields_can_supply() {
        let b = values();
        let r = b.welt.radius_m as f64;
        let origin = point(r, 0.0);
        let pipe = point(r, 100.0);
        let second = point(r, 200.0);
        let orphan = point(r, 400.0);
        let (mut gas, mut buildings) = gas_at(origin);
        insert_building(
            &mut buildings,
            2,
            BuildKind::Pipeline {
                from: BuildingId(1),
            },
            pipe,
        );
        insert_building(
            &mut buildings,
            3,
            BuildKind::Pipeline {
                from: BuildingId(99),
            },
            orphan,
        );
        gas.fields.push(GasField {
            id: GasFieldId(1),
            hex: HexId(1),
            pos: second,
            revealed: false,
        });
        insert_building(
            &mut buildings,
            4,
            BuildKind::Gasanschluss {
                field: GasFieldId(1),
            },
            second,
        );
        let rate = b.versorgung.gas_l_pro_s;
        assert_eq!(
            gas.request(&buildings, &b, origin, rate * 0.5, 1.0),
            rate * 0.5
        );
        assert_eq!(
            gas.request(&buildings, &b, pipe, rate * 2.0, 1.0),
            rate * 0.5
        );
        assert_eq!(gas.request(&buildings, &b, pipe, rate, 1.0), 0.0);
        assert_eq!(gas.request(&buildings, &b, second, rate, 1.0), 0.0);
        assert_eq!(gas.request(&buildings, &b, orphan, rate, 1.0), 0.0);
        assert_eq!(gas.request(&buildings, &b, DVec3::ZERO, rate, 1.0), 0.0);
        assert_eq!(
            gas.delivered.1,
            BTreeSet::from([BuildingId(1), BuildingId(2)])
        );
        gas.fields[1].revealed = true;
        assert_eq!(gas.request(&buildings, &b, second, rate, 1.0), rate);
        assert_eq!(
            gas.delivered.1,
            BTreeSet::from([BuildingId(1), BuildingId(2), BuildingId(4)])
        );
        let mut world = World::new();
        world.insert_resource(gas);
        world.init_resource::<GasFlow>();
        world.run_system_once(publish_flows).unwrap();
        assert_eq!(world.resource::<GasFlow>().0.len(), 3);
        world.run_system_once(reset_budget).unwrap();
        world.run_system_once(publish_flows).unwrap();
        assert!(world.resource::<GasFlow>().0.is_empty());
        let mut gas = world.resource_mut::<GasNetwork>();
        assert_eq!(gas.request(&buildings, &b, origin, rate, 1.0), rate);
        assert_eq!(gas.request(&buildings, &b, second, rate, 1.0), rate);
    }

    fn overlap_gas(b: &Balancing, reverse: bool) -> (GasNetwork, Buildings, [DVec3; 2]) {
        let r = b.welt.radius_m as f64;
        let (mut gas, mut buildings) = gas_at(point(r, 0.0));
        let second = point(r, 20.0);
        gas.fields.push(GasField {
            id: GasFieldId(1),
            hex: HexId(1),
            pos: second,
            revealed: true,
        });
        let mut builds = [
            (
                2,
                BuildKind::Pipeline {
                    from: BuildingId(1),
                },
                point(r, 5.0),
            ),
            (
                4,
                BuildKind::Gasanschluss {
                    field: GasFieldId(1),
                },
                second,
            ),
            (
                5,
                BuildKind::Pipeline {
                    from: BuildingId(4),
                },
                point(r, 18.0),
            ),
        ];
        if reverse {
            builds.reverse();
        }
        for (id, kind, at) in builds {
            insert_building(&mut buildings, id, kind, at);
        }
        (gas, buildings, [point(r, 3.0), point(r, 8.0)])
    }

    #[test]
    fn e231_gas_overlapping_sources_supply_two_consumers_and_partial_remainder() {
        let b = values();
        let budget = b.versorgung.gas_l_pro_s;
        // Both existing distance contracts: legacy surface arc, and Volume
        // actual support-point Euclidean distance. Both initially prefer A.
        for actual_ground in [false, true] {
            for first_fraction in [1.0, 0.25] {
                let mut reference = None;
                for reverse in [false, true] {
                    let (mut gas, buildings, consumers) = overlap_gas(&b, reverse);
                    for pos in consumers {
                        let nearest = gas
                            .tap_at(
                                &buildings,
                                pos,
                                b.versorgung.versorgungsradius_m,
                                actual_ground,
                            )
                            .unwrap();
                        assert_eq!((nearest.0, nearest.1), (BuildingId(1), BuildingId(2)));
                    }
                    let first = gas.request_at(
                        &buildings,
                        &b,
                        consumers[0],
                        budget * first_fraction,
                        1.0,
                        actual_ground,
                    );
                    assert_eq!(first, budget * first_fraction);
                    assert_eq!(gas.delivered.0, BTreeMap::from([(BuildingId(1), first)]));
                    assert_eq!(
                        gas.delivered.1,
                        BTreeSet::from([BuildingId(1), BuildingId(2)])
                    );
                    let second =
                        gas.request_at(&buildings, &b, consumers[1], budget, 1.0, actual_ground);
                    // The second consumer is nearer A, but B can genuinely deliver more.
                    assert_eq!(second, budget);
                    assert_eq!(
                        gas.delivered.0,
                        BTreeMap::from([(BuildingId(1), first), (BuildingId(4), second)])
                    );
                    assert_eq!(
                        gas.delivered.1,
                        BTreeSet::from([
                            BuildingId(1),
                            BuildingId(2),
                            BuildingId(4),
                            BuildingId(5)
                        ])
                    );
                    let rest =
                        gas.request_at(&buildings, &b, consumers[0], budget, 1.0, actual_ground);
                    assert_eq!(rest, budget - first);
                    assert_eq!(first + second + rest, 2.0 * budget);
                    assert_eq!(
                        gas.delivered.0,
                        BTreeMap::from([(BuildingId(1), budget), (BuildingId(4), budget)])
                    );
                    assert_eq!(
                        gas.request_at(&buildings, &b, consumers[1], budget, 1.0, actual_ground),
                        0.0
                    );
                    let result = (gas.delivered.0.clone(), gas.delivered.1.clone());
                    if let Some(ref expected) = reference {
                        assert_eq!(&result, expected);
                    } else {
                        reference = Some(result);
                    }
                    // Only the existing host tick boundary resets the shared budget.
                    let mut world = World::new();
                    world.insert_resource(gas);
                    world.init_resource::<GasFlow>();
                    world.run_system_once(publish_flows).unwrap();
                    assert_eq!(world.resource::<GasFlow>().0.len(), 4);
                    world.run_system_once(reset_budget).unwrap();
                    world.run_system_once(publish_flows).unwrap();
                    assert!(world.resource::<GasFlow>().0.is_empty());
                    assert!(world.resource::<GasNetwork>().delivered.0.is_empty());
                    assert_eq!(
                        world.resource_mut::<GasNetwork>().request_at(
                            &buildings,
                            &b,
                            consumers[1],
                            budget,
                            1.0,
                            actual_ground
                        ),
                        budget
                    );
                }
            }
        }
    }

    #[test]
    fn e231_gas_two_taps_share_one_budget_invalid_or_hidden_sources_do_not_supply() {
        let b = values();
        let budget = b.versorgung.gas_l_pro_s;
        let (mut gas, mut buildings, [first, second]) = overlap_gas(&b, false);
        gas.fields[1].revealed = false;
        // Closer but orphaned and cyclic tap roots cannot become new budgets.
        insert_building(
            &mut buildings,
            6,
            BuildKind::Pipeline {
                from: BuildingId(99),
            },
            first,
        );
        insert_building(
            &mut buildings,
            7,
            BuildKind::Pipeline {
                from: BuildingId(8),
            },
            second,
        );
        insert_building(
            &mut buildings,
            8,
            BuildKind::Pipeline {
                from: BuildingId(7),
            },
            first,
        );
        let (one, two) = (
            gas.request(&buildings, &b, first, budget * 0.25, 1.0),
            gas.request(&buildings, &b, second, budget * 2.0, 1.0),
        );
        assert_eq!((one, two), (budget * 0.25, budget * 0.75));
        assert_eq!(one + two, budget);
        assert_eq!(gas.delivered.0, BTreeMap::from([(BuildingId(1), budget)]));
        assert_eq!(
            gas.delivered.1,
            BTreeSet::from([BuildingId(1), BuildingId(2)])
        );
        assert_eq!(gas.request(&buildings, &b, second, budget, 1.0), 0.0);
        // A genuine tap still exists for pathfinding outside the instant budget.
        assert!(gas.has_supply(&buildings, &b, second, b.versorgung.versorgungsradius_m));
        assert!(gas.nearest_tap(&buildings, second, f64::INFINITY).is_some());
        let mut fresh = GasNetwork::default();
        fresh.fields = gas.fields.clone();
        for (pos, wanted, dt) in [
            (first, f64::NAN, 1.0),
            (first, -1.0, 1.0),
            (first, 1.0, -1.0),
            (first, 1.0, f64::INFINITY),
            (DVec3::ZERO, budget, 1.0),
            (DVec3::NAN, budget, 1.0),
        ] {
            assert_eq!(fresh.request(&buildings, &b, pos, wanted, dt), 0.0);
        }
        for invalid in [f64::NAN, f64::INFINITY, -1.0, 0.0] {
            let mut values = b.clone();
            values.versorgung.gas_l_pro_s = invalid;
            assert_eq!(fresh.request(&buildings, &values, first, budget, 1.0), 0.0);
        }
        for invalid in [f64::NAN, f64::INFINITY, -1.0] {
            let mut values = b.clone();
            values.versorgung.versorgungsradius_m = invalid;
            assert_eq!(fresh.request(&buildings, &values, first, budget, 1.0), 0.0);
        }
        assert!(fresh.delivered.0.is_empty() && fresh.delivered.1.is_empty());
        // Nonfinite usage on A is not a free budget; confirmed revealed B can supply.
        fresh.fields[1].revealed = true;
        fresh.delivered.0.insert(BuildingId(1), f64::NAN);
        assert_eq!(fresh.request(&buildings, &b, first, budget, 1.0), budget);
        assert!(fresh.delivered.0[&BuildingId(1)].is_nan());
        assert_eq!(fresh.delivered.0[&BuildingId(4)], budget);
        assert_eq!(
            fresh.delivered.1,
            BTreeSet::from([BuildingId(4), BuildingId(5)])
        );
        assert_eq!(fresh.request(&buildings, &b, second, budget, 1.0), 0.0);
    }

    #[test]
    fn e231_gas_equal_amount_and_distance_uses_stable_tap_id() {
        let b = values();
        let r = b.welt.radius_m as f64;
        let at = point(r, 0.0);
        let budget = b.versorgung.gas_l_pro_s;
        for actual_ground in [false, true] {
            let mut gas = GasNetwork::default();
            gas.fields = vec![
                GasField {
                    id: GasFieldId(0),
                    hex: HexId(0),
                    pos: point(r, -10.0),
                    revealed: true,
                },
                GasField {
                    id: GasFieldId(1),
                    hex: HexId(1),
                    pos: point(r, 10.0),
                    revealed: true,
                },
            ];
            let mut buildings = Buildings::default();
            insert_building(
                &mut buildings,
                9,
                BuildKind::Gasanschluss {
                    field: GasFieldId(0),
                },
                gas.fields[0].pos,
            );
            insert_building(
                &mut buildings,
                3,
                BuildKind::Gasanschluss {
                    field: GasFieldId(1),
                },
                gas.fields[1].pos,
            );
            assert_eq!(
                gas.tap_at(
                    &buildings,
                    at,
                    b.versorgung.versorgungsradius_m,
                    actual_ground
                )
                .unwrap()
                .1,
                BuildingId(3)
            );
            assert_eq!(
                gas.request_at(&buildings, &b, at, budget, 1.0, actual_ground),
                budget
            );
            assert_eq!(gas.delivered.0, BTreeMap::from([(BuildingId(3), budget)]));
        }
    }

    #[test]
    fn start_source_and_actual_ice_reveal() {
        let mut world = World::new();
        let mut b = values();
        b.welt.gasfeld_chance_pro_hex = 1.0;
        let grid = PlanetGrid::new(b.welt.radius_m as f64, b.welt.hex_ziel_m2);
        let spawn = spawn_pose(&grid, PlayerId::HOST).pos;
        let ice = IceWorld::new(&grid, b.welt.abschluss_prozent);
        world.insert_resource(ice);
        world.insert_resource(grid);
        world.insert_resource(b);
        world.insert_resource(RoundInfo { seed: 42 });
        world.init_resource::<GasNetwork>();
        world.run_system_once(place_fields).unwrap();
        let gas = world.resource::<GasNetwork>();
        assert!(gas.fields[0].revealed);
        let distance = ground_distance(gas.fields[0].pos, spawn);
        assert!((STARTQUELLE_ABSTAND_M[0]..=STARTQUELLE_ABSTAND_M[1]).contains(&distance));
        let hidden = gas.fields[1].clone();
        assert!(!hidden.revealed);
        let hit = SurfaceHit {
            cause: Cause::Player(PlayerId::HOST),
            shape: HitShape::Disc {
                center: hidden.pos.normalize(),
                radius_m: 2.0,
            },
            thermal: None,
            max_area_m2: None,
        };
        let thaw = world.resource_scope(|world, mut ice: Mut<IceWorld>| {
            ice.apply(world.resource::<PlanetGrid>(), &[hit])
        });
        assert!(!thaw.is_empty());
        world.insert_resource(TickThaw(thaw));
        world.run_system_once(reveal_fields).unwrap();
        assert!(world.resource::<GasNetwork>().fields[hidden.id.0 as usize].revealed);
    }

    #[test]
    fn volume_starter_gas_is_known_locked_and_reveals_from_local_excavation() {
        use crate::{economy::ledger::Ledger, planet::excavation::VolumeHit, tools::thermal};
        let values = values();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let ice = thermal::fixture_volume_ice(&values, &grid);
        let home = crate::game::home_base::HomeBase::preview(&grid, &values.homebase);
        let mut world = World::new();
        world.insert_resource(grid);
        world.insert_resource(values);
        world.insert_resource(ice);
        world.insert_resource(home);
        world.insert_resource(RoundInfo { seed: 42 });
        world.init_resource::<GasNetwork>();
        world.init_resource::<TickThaw>();
        world.init_resource::<Ledger>();
        world.run_system_once(place_fields).unwrap();
        prepare_new_volume_fields(&mut world);
        let field = world.resource::<GasNetwork>().fields[0].clone();
        assert!(!field.revealed);
        let dir = field.pos.normalize();
        let before = world
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .sample(world.resource::<PlanetGrid>(), dir)
            .unwrap();
        assert!(before.remaining_m > 0.0);
        assert!((field.pos.length() - before.outer_radius_m).abs() < 1e-8);
        let (report, receipt) = world.resource_scope(|w, mut ice: Mut<IceWorld>| {
            w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                let volume = ice.volume_mut().unwrap();
                let thermal =
                    thermal::vehicle_hit(&volume.profile, "raumschiff", std::f64::consts::PI * 4.0)
                        .unwrap();
                let hit = VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::GUEST),
                        shape: HitShape::Disc {
                            center: dir,
                            radius_m: 2.0,
                        },
                        max_area_m2: None,
                        thermal: Some(thermal),
                    },
                    thermal,
                };
                volume
                    .process(
                        w.resource::<PlanetGrid>(),
                        w.resource::<Balancing>(),
                        &mut ledger,
                        &[hit],
                    )
                    .unwrap()
            })
        });
        assert!(!report.deltas.is_empty());
        assert!(report.deltas.iter().all(|d| !d.completed));
        world.insert_resource(TickVolume {
            deltas: report.deltas,
            contacts: report.contacts,
            receipt,
        });
        world.run_system_once(reveal_fields).unwrap();
        let after = &world.resource::<GasNetwork>().fields[0];
        assert!(
            after.revealed,
            "local column, not whole field, must reveal source"
        );
        assert!((after.pos.length() - before.ground_radius_m).abs() < 1e-8);
        assert!(!world.resource::<IceWorld>().is_complete(after.hex));
        world.run_system_once(reveal_fields).unwrap();
        assert!(world.resource::<GasNetwork>().fields[0].revealed);
    }
    #[test]
    fn e204_real_generated_reveal_shared_finite_tap_delivery_stale_quote_and_restore() {
        use crate::{
            economy::ledger::Ledger,
            planet::excavation::VolumeHit,
            session::{
                Players, Role,
                mode::{ModePreview, ModeRecord, Rules, WorldMode},
            },
            supply::gas_pulse::{self, GasReservePolicy, PulseUnavailable},
            tools::thermal,
        };
        let values = values();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let ice = thermal::fixture_volume_ice(&values, &grid);
        let home = crate::game::home_base::HomeBase::preview(&grid, &values.homebase);
        let actual = ice.volume().unwrap();
        let rules = Rules {
            seed: actual.profile.seed,
            balancing: &values,
            volume: Some(&actual.profile),
            campaign: None,
        };
        let ctx = crate::test_world::Context::default();
        let mode = ModeRecord::create(
            &ModePreview::inspect(WorldMode::Freeplay, rules, &ctx).unwrap(),
            rules,
            &ctx,
        )
        .unwrap();
        assert!(!mode.prospectively_eligible());
        let mut policy =
            GasReservePolicy::from_canonical_toml(include_str!("../../assets/balancing.toml"))
                .unwrap()
                .unwrap();
        assert!(
            !policy.enabled,
            "ordinary stock source must remain unchanged"
        );
        policy.enabled = true;
        policy.initial_game_l = 3;
        policy.action_cost_game_l = 1;
        let mut world = World::new();
        world.insert_resource(grid);
        world.insert_resource(values);
        world.insert_resource(ice);
        world.insert_resource(home);
        world.insert_resource(RoundInfo { seed: 42 });
        world.init_resource::<GasNetwork>();
        world.init_resource::<TickThaw>();
        world.init_resource::<Ledger>();
        world.run_system_once(place_fields).unwrap();
        prepare_new_volume_fields(&mut world);
        let field = world.resource::<GasNetwork>().fields[0].clone();
        assert!(!field.revealed);
        let original = postcard::to_stdvec(world.resource::<GasNetwork>()).unwrap();
        world.resource_scope(|w, mut gas: Mut<GasNetwork>| {
            gas.install_fresh_finite(
                Role::Host,
                &mode,
                w.resource::<IceWorld>().volume().unwrap(),
                w.resource::<PlanetGrid>(),
                policy.clone(),
            )
            .unwrap();
            // Old wire bytes remain exactly unchanged despite true local stock.
            assert_eq!(postcard::to_stdvec(&*gas).unwrap(), original);
            let old_wire: GasNetwork = postcard::from_bytes(&original).unwrap();
            assert!(old_wire.finite_reserve().is_none());
            assert_eq!(
                gas.finite_reserve().unwrap().remaining_game_l(field.id),
                Some(3.)
            );
            assert!(
                gas.install_fresh_finite(
                    Role::Host,
                    &mode,
                    w.resource::<IceWorld>().volume().unwrap(),
                    w.resource::<PlanetGrid>(),
                    policy.clone()
                )
                .is_err()
            );
        });
        // Same confirmed local E109 reveal path as existing regression: real
        // generated column removal, not a synthetic revealed GasField flag.
        let (report, receipt) = world.resource_scope(|w, mut ice: Mut<IceWorld>| {
            w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                let volume = ice.volume_mut().unwrap();
                let thermal =
                    thermal::vehicle_hit(&volume.profile, "raumschiff", std::f64::consts::PI * 4.)
                        .unwrap();
                let h = VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::HOST),
                        shape: HitShape::Disc {
                            center: field.pos.normalize(),
                            radius_m: 2.,
                        },
                        max_area_m2: None,
                        thermal: Some(thermal),
                    },
                    thermal,
                };
                volume
                    .process(
                        w.resource::<PlanetGrid>(),
                        w.resource::<Balancing>(),
                        &mut ledger,
                        &[h],
                    )
                    .unwrap()
            })
        });
        assert!(receipt.is_some() && !report.deltas.is_empty());
        world.insert_resource(TickVolume {
            deltas: report.deltas,
            contacts: report.contacts,
            receipt,
        });
        world.run_system_once(reveal_fields).unwrap();
        let f = world.resource::<GasNetwork>().fields[0].clone();
        assert!(f.revealed);
        let mut buildings = Buildings::default();
        insert_building(
            &mut buildings,
            1,
            BuildKind::Gasanschluss { field: f.id },
            f.pos,
        );
        let tap = f.pos + f.pos.normalize().any_orthonormal_vector() * 1.5;
        insert_building(
            &mut buildings,
            2,
            BuildKind::Pipeline {
                from: BuildingId(1),
            },
            tap,
        );
        let mut players = Players::default();
        let pose = PlayerPose {
            pos: f.pos,
            look: f.pos.normalize().any_orthonormal_vector(),
        };
        players.join(PlayerId::HOST, pose);
        players.join(PlayerId::GUEST, pose);
        let quote = |w: &World, actor| {
            gas_pulse::preview(
                Role::Host,
                7,
                &mode,
                w.resource::<IceWorld>().volume().unwrap(),
                w.resource::<PlanetGrid>(),
                &players,
                w.resource::<GasNetwork>(),
                &buildings,
                &GasFlow::default(),
                w.resource::<Balancing>(),
                actor,
                f.id,
            )
            .unwrap()
        };
        let host_quote = quote(&world, PlayerId::HOST);
        let guest_quote = quote(&world, PlayerId::GUEST);
        assert_eq!(host_quote.reserve_game_l, Some(3.));
        assert_eq!(host_quote.connected_taps, 2);
        assert_eq!(
            host_quote.blocked,
            PulseUnavailable::NoEnvironmentalSourceAdapter
        );
        assert_eq!(
            gas_pulse::confirm_preview(&host_quote, &host_quote, PlayerId::HOST),
            Err(PulseUnavailable::NoEnvironmentalSourceAdapter)
        );
        assert_eq!(
            gas_pulse::confirm_preview(&host_quote, &host_quote, PlayerId::GUEST),
            Err(PulseUnavailable::StaleConfirmation)
        );
        let before = world
            .resource::<GasNetwork>()
            .finite_reserve()
            .unwrap()
            .encode()
            .unwrap();
        let legacy = postcard::to_stdvec(world.resource::<GasNetwork>()).unwrap();
        let budget = world.resource::<Balancing>().versorgung.gas_l_pro_s;
        world.resource_scope(|w, mut gas: Mut<GasNetwork>| {
            let first = gas
                .request_at_receipt(
                    &buildings,
                    w.resource::<Balancing>(),
                    tap,
                    budget.min(1.25),
                    1.,
                    true,
                )
                .expect("actual tap allocation");
            assert_eq!(first.source, BuildingId(1));
            assert_eq!(first.tap, BuildingId(2));
            assert_eq!(first.position, tap);
            let second = gas.request_at(
                &buildings,
                w.resource::<Balancing>(),
                f.pos,
                budget,
                1.,
                true,
            );
            assert!((first.delivered_l + second - budget.min(3.)).abs() < 2e-6);
            assert_eq!(
                postcard::to_stdvec(&*gas).unwrap(),
                legacy,
                "finite runtime quantities never changed legacy DTO"
            );
        });
        // Both actual actors' explicit old quotes are stale after a real
        // simultaneous tank draw: not one further stock debit from preview.
        for (old, actor) in [(host_quote, PlayerId::HOST), (guest_quote, PlayerId::GUEST)] {
            assert_eq!(
                gas_pulse::confirm_preview(&old, &quote(&world, actor), actor),
                Err(PulseUnavailable::StaleConfirmation)
            );
        }
        world.run_system_once(reset_budget).unwrap();
        world.resource_scope(|w, mut gas: Mut<GasNetwork>| {
            let rest = gas
                .finite_reserve()
                .unwrap()
                .remaining_game_l(f.id)
                .unwrap();
            let actual = gas.request_at(&buildings, w.resource::<Balancing>(), tap, 100., 1., true);
            assert!((actual - rest).abs() < 2e-6);
            assert_eq!(
                gas.finite_reserve().unwrap().remaining_game_l(f.id),
                Some(0.)
            );
            assert_eq!(
                gas.request_at(&buildings, w.resource::<Balancing>(), f.pos, 100., 1., true),
                0.
            );
            assert!(!gas.has_supply(&buildings, w.resource::<Balancing>(), f.pos, 5.));
            assert!(
                gas.restore_finite(
                    &mode,
                    w.resource::<IceWorld>().volume().unwrap(),
                    w.resource::<PlanetGrid>(),
                    Some(&policy),
                    Some(&before)
                )
                .is_err(),
                "no retroactive reserve refill"
            );
            assert!(
                gas.restore_finite(
                    &mode,
                    w.resource::<IceWorld>().volume().unwrap(),
                    w.resource::<PlanetGrid>(),
                    Some(&policy),
                    None
                )
                .is_err()
            );
            let mut blobs = Vec::new();
            assert!(
                gas_pulse::append_reserve_blob(&gas, &mut blobs)
                    .unwrap()
                    .is_some()
            );
            assert!(gas_pulse::append_reserve_blob(&gas, &mut blobs).is_err());
            let sidecar = gas_pulse::take_reserve_blob(&mut blobs).unwrap().unwrap();
            let mut restored: GasNetwork = postcard::from_bytes(&legacy).unwrap();
            assert!(restored.finite_reserve().is_none());
            assert!(
                restored
                    .restore_finite(
                        &mode,
                        w.resource::<IceWorld>().volume().unwrap(),
                        w.resource::<PlanetGrid>(),
                        Some(&policy),
                        None
                    )
                    .is_err()
            );
            assert!(
                restored
                    .restore_finite(
                        &mode,
                        w.resource::<IceWorld>().volume().unwrap(),
                        w.resource::<PlanetGrid>(),
                        None,
                        Some(&sidecar)
                    )
                    .is_err()
            );
            let mut wrong_policy = policy.clone();
            wrong_policy.initial_game_l += 1;
            assert!(
                restored
                    .restore_finite(
                        &mode,
                        w.resource::<IceWorld>().volume().unwrap(),
                        w.resource::<PlanetGrid>(),
                        Some(&wrong_policy),
                        Some(&sidecar)
                    )
                    .is_err()
            );
            restored
                .restore_finite(
                    &mode,
                    w.resource::<IceWorld>().volume().unwrap(),
                    w.resource::<PlanetGrid>(),
                    Some(&policy),
                    Some(&sidecar),
                )
                .unwrap();
            assert_eq!(restored.finite_reserve(), gas.finite_reserve());
            assert_eq!(
                restored.request_at(&buildings, w.resource::<Balancing>(), tap, 100., 1., true),
                0.
            );
        });
        eprintln!(
            "E204 actual generated field {} revealed by real confirmed local E97 removal; shared tap delivery consumed exactly 3 game litres, dual stale confirmation blocked, zero reserve restored without rebooking",
            f.id.0
        );
    }
}
