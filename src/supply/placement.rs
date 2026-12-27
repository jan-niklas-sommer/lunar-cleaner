//! Versorgungsbauten kaufen und platzieren.
//!
//! Netzmodell: Ein Gasanschluss sitzt auf einem aufgedeckten Gasfeld. Eine
//! `Pipeline { from }` führt vom Bau `from` entlang des Großkreises bis `pos`,
//! ihr Ende trägt weitere Leitungen. Solarzellen hängen an einem Speicher.
//! Vorschau und Host prüfen mit derselben Funktion [`check_build`].

use crate::{
    economy::ledger::Ledger,
    input::{
        HudLines, InputMode, Toasts,
        gamepad::{ControlAction, ControllerContext, ControllerFrame},
    },
    models::{
        registry::{ModelFallback, ModelTint},
        supply::{BuildingVisualId, building_slot, pipe_slot, pipe_support_slot},
    },
    palette,
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        surface_query::{
            ContactKind, DepthSurface, RadialBounds, RadialSurface, raycast, segment_cast,
        },
    },
    session::{
        GameState, LocalPlayer, Outbox, Players, ReplicateAppExt, SimSet, SnapshotEpoch,
        TickActions, types::*,
    },
    vehicles::terrain_contact::{
        ContactFrame, ContactSpec, ContactSurface, GroundSample, VolumeContact, support_frame,
    },
    world_origin::{AbsolutePosition, MainCamera, WorldOrigin, render_translation},
};
use bevy::{math::DVec3, prelude::*};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::gas::GasNetwork;
use crate::balancing::Balancing;

/// Kürzere Leitungen wären nur doppelte Zapfstellen am selben Ort.
const MIN_PIPE_M: f64 = 1.0;
/// Höchste Länge eines gezeichneten Leitungsstücks
const SEGMENT_M: f64 = 10.0;
const PIPE_HEIGHT_M: f64 = 0.4;
const PIPE_RADIUS_M: f32 = 0.2;

const HUD_KEYS: [&str; 3] = ["bau_1", "bau_2", "bau_3"];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Building {
    pub id: BuildingId,
    pub kind: BuildKind,
    /// Punkt auf der Oberfläche
    pub pos: DVec3,
    /// Tangentiale Ausrichtung, Einheitsvektor
    pub heading: DVec3,
}

/// Repliziert als "bauten".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Buildings {
    pub all: BTreeMap<BuildingId, Building>,
    pub next: u32,
}

/// Was der lokale Spieler gerade platziert. Shop setzt es, E19 zeigt die
/// Vorschau, wählt das passende Ziel (Gasfeld, Leitungsende, Speicher) und baut.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BuildMode {
    #[default]
    Off,
    Gasanschluss,
    Pipeline,
    Speicher,
    Solarzelle,
}

// --- Regeln ---

/// Bogenlänge zwischen zwei Richtungen; die Höhe der Punkte ist egal.
/// `atan2` bleibt bei sehr kleinen und sehr großen Winkeln genau.
pub fn surface_distance(a: DVec3, b: DVec3, radius_m: f64) -> f64 {
    a.cross(b).length().atan2(a.dot(b)) * radius_m
}

/// Einheitsvektor auf dem Großkreis von `a` nach `b`, `t` von 0 bis 1.
pub fn great_circle(a: DVec3, b: DVec3, t: f64) -> DVec3 {
    let start = a.normalize();
    let axis = a.cross(b).normalize_or(start.any_orthonormal_vector());
    let angle = surface_distance(a, b, 1.0) * t;
    start * angle.cos() + axis.cross(start) * angle.sin()
}

/// Tangentialer Einheitsvektor bei `pos`, möglichst nahe an `wish`.
pub fn tangent(pos: DVec3, wish: DVec3) -> DVec3 {
    let up = pos.normalize();
    let wish = wish.normalize_or_zero();
    (wish - up * wish.dot(up))
        .try_normalize()
        .unwrap_or_else(|| up.any_orthonormal_vector())
}

/// Bau, an dem Leitung oder Kabel hängt.
fn anchor(kind: &BuildKind) -> Option<BuildingId> {
    match *kind {
        BuildKind::Pipeline { from } => Some(from),
        BuildKind::Solarzelle { speicher } => Some(speicher),
        BuildKind::Gasanschluss { .. } | BuildKind::Speicher => None,
    }
}

fn is_gas_tap(kind: &BuildKind) -> bool {
    matches!(
        kind,
        BuildKind::Gasanschluss { .. } | BuildKind::Pipeline { .. }
    )
}

fn has_tap(buildings: &Buildings, field: GasFieldId) -> bool {
    buildings
        .all
        .values()
        .any(|b| b.kind == BuildKind::Gasanschluss { field })
}

/// Preis aus dem Balancing. `None`, wenn die Leitung keinen Anfang hat.
pub fn build_price(
    values: &Balancing,
    buildings: &Buildings,
    radius_m: f64,
    kind: &BuildKind,
    at: DVec3,
) -> Option<f64> {
    let supply = &values.versorgung;
    Some(match kind {
        BuildKind::Gasanschluss { .. } => supply.gasanschluss_preis,
        BuildKind::Speicher => supply.speicher_preis,
        BuildKind::Solarzelle { .. } => supply.solarzelle_preis,
        BuildKind::Pipeline { from } => {
            let from = buildings.all.get(from)?;
            supply.pipeline_preis_pro_m * surface_distance(from.pos, at, radius_m)
        }
    })
}

/// Tatsächlicher Bauort auf der Oberfläche; Anschlüsse rasten auf ihr Gasfeld ein.
pub fn build_position(
    gas: &GasNetwork,
    radius_m: f64,
    kind: &BuildKind,
    at: DVec3,
) -> Option<DVec3> {
    let at = match kind {
        BuildKind::Gasanschluss { field } => gas.fields.iter().find(|f| f.id == *field)?.pos,
        _ => at,
    };
    Some(at.try_normalize()? * radius_m)
}

/// Prüft alles außer dem Kontostand. Liefert den Preis oder den Ablehnungsgrund.
pub fn check_build(
    values: &Balancing,
    buildings: &Buildings,
    gas: &GasNetwork,
    radius_m: f64,
    player: DVec3,
    kind: &BuildKind,
    at: DVec3,
) -> Result<f64, &'static str> {
    let supply = &values.versorgung;
    let pos = build_position(gas, radius_m, kind, at).ok_or("Ungültiger Bauort")?;

    let from = anchor(kind).map(|id| buildings.all.get(&id));
    match kind {
        BuildKind::Gasanschluss { field } => {
            if !gas.fields.iter().any(|f| f.id == *field && f.revealed) {
                return Err("Gasfeld ist nicht freigelegt");
            }
            if has_tap(buildings, *field) {
                return Err("Gasfeld ist schon angeschlossen");
            }
        }
        BuildKind::Pipeline { .. } => {
            let Some(from) = from.flatten().filter(|b| is_gas_tap(&b.kind)) else {
                return Err("Kein Anschluss für die Leitung");
            };
            let length = surface_distance(from.pos, pos, radius_m);
            if length < MIN_PIPE_M {
                return Err("Leitung ist zu kurz");
            }
            // Am Gegenpol wäre der Verlauf des Großkreises beliebig.
            if length > radius_m * std::f64::consts::PI - MIN_PIPE_M {
                return Err("Ziel liegt genau gegenüber");
            }
        }
        BuildKind::Speicher => {}
        BuildKind::Solarzelle { .. } => {
            let Some(store) = from
                .flatten()
                .filter(|b| matches!(b.kind, BuildKind::Speicher))
            else {
                return Err("Kein Speicher für die Solarzelle");
            };
            if surface_distance(store.pos, pos, radius_m) > supply.kabel_max_m {
                return Err("Speicher ist zu weit entfernt");
            }
        }
    }

    // Umgekehrt formuliert, damit auch NaN abgelehnt wird.
    let reachable = surface_distance(player, pos, radius_m) <= supply.baureichweite_m;
    if !reachable {
        return Err("Bauort ist zu weit entfernt");
    }
    let too_close = |other: DVec3| surface_distance(other, pos, radius_m) < supply.bauabstand_m;
    let connected = match kind {
        BuildKind::Pipeline { from } => Some(*from),
        _ => None,
    };
    if buildings
        .all
        .values()
        .any(|b| Some(b.id) != connected && too_close(b.pos))
    {
        return Err("Zu nah an einem anderen Bau");
    }
    // Bauten lassen sich nicht abreißen: ein zugebautes Gasfeld wäre verloren.
    if !matches!(kind, BuildKind::Gasanschluss { .. })
        && gas
            .fields
            .iter()
            .any(|f| f.revealed && too_close(f.pos) && !has_tap(buildings, f.id))
    {
        return Err("Platz für den Gasanschluss freihalten");
    }
    build_price(values, buildings, radius_m, kind, pos)
        .filter(|price| price.is_finite())
        .ok_or("Kein gültiger Preis")
}

/// Volume mode builds only on the real exposed, dry, load-bearing plane.
/// Legacy pricing, gas/inventory relationships and the position in field
/// coordinates remain unchanged. No ledger order is attempted before this.
fn foundation_key(kind: &BuildKind) -> &'static str {
    match kind {
        BuildKind::Gasanschluss { .. } => "gasanschluss",
        BuildKind::Pipeline { .. } => "pipeline",
        BuildKind::Speicher => "speicher",
        BuildKind::Solarzelle { .. } => "solarzelle",
    }
}

fn foundation_frame(
    terrain: &impl ContactSurface,
    spec: &ContactSpec,
    at: DVec3,
    heading: DVec3,
) -> Result<ContactFrame, &'static str> {
    let up = at.try_normalize().ok_or("Ungültiger Bauort")?;
    let heading = tangent(up, heading);
    let frame =
        support_frame(terrain, spec, up, heading).ok_or("Kein tragfähiger Boden am Bauort")?;
    if !frame.all_cleared {
        return Err("Fundament vollständig bis zum Grund freilegen");
    }
    if frame.obstruction(spec).is_some() {
        return Err("Fundament braucht trockenen, ausreichend ebenen Grund");
    }
    Ok(frame)
}

/// The same deterministic support points are used by host, ghost and real
/// model. They may follow a sloping depression rather than the old sphere.
/// Bounded even for malicious opposite-pole build requests.
fn supported_path(
    terrain: &impl ContactSurface,
    spec: &ContactSpec,
    spacing: f64,
    from: DVec3,
    to: DVec3,
) -> Result<Vec<DVec3>, &'static str> {
    let distance = surface_distance(from, to, terrain.reference_radius_m());
    if !distance.is_finite() || !(spacing > 0.0 && spacing.is_finite()) {
        return Err("Ungültiger Leitungsverlauf");
    }
    let count = (distance / spacing).ceil().max(1.0);
    if count > 2048.0 {
        return Err("Leitung in kürzeren Abschnitten bauen");
    }
    let steps = count as usize;
    let mut points = Vec::with_capacity(steps + 1);
    points.push(from);
    for i in 1..steps {
        let t = i as f64 / steps as f64;
        let dir = great_circle(from, to, t);
        let heading = tangent(dir, to - from);
        let frame = foundation_frame(terrain, spec, dir, heading)?;
        points.push(dir * frame.radius_m);
    }
    points.push(to);
    for pair in points.windows(2) {
        let horizontal = surface_distance(pair[0], pair[1], terrain.reference_radius_m());
        let rise = (pair[0].length() - pair[1].length()).abs();
        if rise.atan2(horizontal).to_degrees() > spec.neigung_grad {
            return Err("Leitungsverlauf über zu steile Stufe");
        }
    }
    Ok(points)
}

/// Tilt a physical cradle to the same plane its load-bearing base was
/// validated on, and lift the pipe centerline along that normal. This also
/// provides the exact lower-chord direction for host placement checks.
fn pipe_normals(terrain: &impl ContactSurface, spec: &ContactSpec, points: &[DVec3]) -> Vec<DVec3> {
    (0..points.len())
        .map(|i| {
            let at = points[i];
            let direction = points[(i + 1).min(points.len() - 1)] - points[i.saturating_sub(1)];
            support_frame(terrain, spec, at, tangent(at, direction))
                .map_or_else(|| at.normalize(), |p| p.normal)
        })
        .collect()
}

/// Immutable bed route, proven clear for the lower surface of the line.
/// The placed nodes themselves have load-bearing foundations. A narrow ice
/// ridge between supports cannot be hidden by straight chord interpolation.
pub(crate) fn connection_ground_path(
    terrain: &VolumeContact,
    from: DVec3,
    to: DVec3,
    cable: bool,
) -> Result<Vec<DVec3>, &'static str> {
    let config = &terrain.profile().strata.fahrwerk;
    let spacing = if cable {
        config.leitungsauflager_m.min(1.0)
    } else {
        config.leitungsauflager_m
    };
    let points = supported_path(terrain, &config.fundamente["pipeline"], spacing, from, to)?;
    let surface = DepthSurface::new(terrain.grid, terrain.volume);
    check_lower_chords(
        &surface,
        terrain,
        &config.fundamente["pipeline"],
        &points,
        cable,
    )?;
    Ok(points)
}

fn check_lower_chords(
    surface: &impl RadialSurface,
    terrain: &impl ContactSurface,
    spec: &ContactSpec,
    points: &[DVec3],
    cable: bool,
) -> Result<(), &'static str> {
    let clearance = if cable {
        0.045
    } else {
        PIPE_HEIGHT_M - f64::from(PIPE_RADIUS_M)
    };
    let normals = if cable {
        points.iter().map(|p| p.normalize()).collect()
    } else {
        pipe_normals(terrain, spec, points)
    };
    for (p, n) in points.windows(2).zip(normals.windows(2)) {
        let a = p[0] + n[0] * clearance;
        let b = p[1] + n[1] * clearance;
        if !matches!(segment_cast(surface, a, b), Ok(None)) {
            return Err("Leitung/Kabel kreuzt Eis oder eine Bodenstufe");
        }
    }
    Ok(())
}

/// Review-only prospective survey of the generated natural bed. Does NOT
/// claim ice is cleared in the game and is NEVER used by host placement.
/// Longitudinal height checks alone miss lateral slope at a support; survey
/// uses the *same* foundation points, plane fit, slope and roughness limits
/// before selecting a candidate for real excavation and purchase.
struct SurveyBed<'a, 'v> {
    contact: &'a VolumeContact<'v>,
}
impl ContactSurface for SurveyBed<'_, '_> {
    fn reference_radius_m(&self) -> f64 {
        self.contact.grid.radius()
    }
    fn sample_step_m(&self) -> f64 {
        self.contact.sample_step_m()
    }
    fn sample(&self, dir: DVec3) -> Option<GroundSample> {
        let bed = self.contact.volume.relief.ground_radius(dir)?;
        let sea = self.contact.grid.radius() + self.contact.profile().strata.relief.kueste_hoehe_m;
        // Investigate only genuinely dry candidate sites with a small margin.
        if bed <= sea + 0.4 {
            return None;
        }
        Some(GroundSample {
            terrain_radius_m: bed,
            water_radius_m: None,
            cleared: true,
        })
    }
}
impl RadialSurface for SurveyBed<'_, '_> {
    fn reference_radius_m(&self) -> f64 {
        self.contact.grid.radius()
    }
    fn sample_step_m(&self) -> f64 {
        self.contact.sample_step_m()
    }
    fn radial_bounds(&self) -> RadialBounds {
        DepthSurface::new(self.contact.grid, self.contact.volume).radial_bounds()
    }
    fn outer_radius_m(&self, dir: DVec3) -> Option<f64> {
        self.contact.volume.relief.ground_radius(dir)
    }
}
pub(crate) fn survey_connection(
    contact: &VolumeContact,
    from: DVec3,
    to: DVec3,
    heading: DVec3,
    from_key: &str,
    to_key: &str,
    cable: bool,
) -> Option<Vec<DVec3>> {
    let survey = SurveyBed { contact };
    let config = &contact.profile().strata.fahrwerk;
    let spec = &config.fundamente["pipeline"];
    let a = foundation_frame(&survey, config.fundamente.get(from_key)?, from, heading).ok()?;
    let b = foundation_frame(&survey, config.fundamente.get(to_key)?, to, heading).ok()?;
    let spacing = if cable {
        config.leitungsauflager_m.min(1.0)
    } else {
        config.leitungsauflager_m
    };
    let points = supported_path(
        &survey,
        spec,
        spacing,
        from.normalize() * a.radius_m,
        to.normalize() * b.radius_m,
    )
    .ok()?;
    check_lower_chords(&survey, &survey, spec, &points, cable).ok()?;
    Some(points)
}

fn position_on_surface(
    gas: &GasNetwork,
    radius: f64,
    kind: &BuildKind,
    at: DVec3,
    terrain: Option<&VolumeContact>,
) -> Option<DVec3> {
    let reference = build_position(gas, radius, kind, at)?;
    match terrain {
        Some(t) => Some(reference.normalize() * t.sample(reference)?.terrain_radius_m),
        None => Some(reference),
    }
}

fn build_pose(
    values: &Balancing,
    buildings: &Buildings,
    gas: &GasNetwork,
    radius: f64,
    player: DVec3,
    kind: &BuildKind,
    at: DVec3,
    heading: DVec3,
    terrain: Option<&VolumeContact>,
) -> Result<(f64, DVec3, DVec3, Option<Vec<DVec3>>), &'static str> {
    let price = check_build(values, buildings, gas, radius, player, kind, at)?;
    let pos = position_on_surface(gas, radius, kind, at, terrain).ok_or("Ungültiger Bauort")?;
    let Some(terrain) = terrain else {
        return Ok((price, pos, pos.normalize(), None));
    };
    // Reach in this mode also includes real altitude difference; no building
    // from a remote deck or through an enormously deep shaft.
    if player.distance(pos) > values.versorgung.baureichweite_m {
        return Err("Bauort ist zu weit entfernt");
    }
    let spec = &terrain.profile().strata.fahrwerk.fundamente[foundation_key(kind)];
    let frame = foundation_frame(terrain, spec, pos, heading)?;
    let pos = pos.normalize() * frame.radius_m;
    let points = anchor(kind)
        .and_then(|id| buildings.all.get(&id))
        .map(|from| {
            connection_ground_path(
                terrain,
                from.pos,
                pos,
                matches!(kind, BuildKind::Solarzelle { .. }),
            )
        })
        .transpose()?;
    Ok((price, pos, frame.normal, points))
}

/// Shared station clearance for host placement and its local preview.
fn check_station(
    base: Option<&crate::game::home_base::HomeBase>,
    values: &Balancing,
    buildings: &Buildings,
    gas: &GasNetwork,
    radius: f64,
    kind: &BuildKind,
    at: DVec3,
) -> Result<(), &'static str> {
    let Some(base) = base.filter(|b| b.enabled) else {
        return Ok(());
    };
    let pos = build_position(gas, radius, kind, at).ok_or("Ungültiger Bauort")?;
    if base.reserves_surface(pos, values.versorgung.bauabstand_m) {
        return Err("Freien Bereich außerhalb der Homebase wählen.");
    }
    // A long connection may have safe endpoints but cross the station.
    if let Some(from) = anchor(kind).and_then(|id| buildings.all.get(&id)) {
        let start = from.pos.normalize();
        let end = pos.normalize();
        let angle = start.angle_between(end);
        let len = angle * radius;
        if len > 0.01 {
            let axis = start.cross(end).normalize_or_zero();
            if axis.length_squared() > 0.0 {
                let nearest = (base.anchor - axis * base.anchor.dot(axis)).normalize_or(start);
                let along = axis.dot(start.cross(nearest)).atan2(start.dot(nearest)) * radius;
                let near = along.clamp(0.0, len);
                let half = base
                    .spec
                    .deck_width_m
                    .max(base.spec.deck_length_m + base.spec.ramp_length_m)
                    + values.versorgung.bauabstand_m;
                let a = (near - half).max(0.0);
                let b = (near + half).min(len);
                for i in 0..=((b - a).ceil() as usize) {
                    let dist = (a + i as f64).min(b);
                    if base.reserves_surface(great_circle(start, end, dist / len) * radius, 0.5) {
                        return Err("Leitung oder Kabel darf nicht durch die Homebase führen.");
                    }
                }
            }
        }
    }
    Ok(())
}
/// Vorderster Schnittpunkt eines Sehstrahls mit der Planetenoberfläche.
fn aim_at_ground(eye: DVec3, look: DVec3, radius_m: f64) -> Option<DVec3> {
    let along = eye.dot(look);
    let outside = eye.length_squared() - radius_m * radius_m;
    let discriminant = along * along - outside;
    if along >= 0.0 || outside <= 0.0 || discriminant < 0.0 {
        return None;
    }
    Some(eye + look * (outside / (discriminant.sqrt() - along)))
}

// --- Host ---

fn place_buildings(
    actions: Res<TickActions>,
    values: Res<Balancing>,
    grid: Res<PlanetGrid>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    gas: Res<GasNetwork>,
    mut buildings: ResMut<Buildings>,
    mut ledger: ResMut<Ledger>,
    mut toasts: ResMut<Toasts>,
    base: Option<Res<crate::game::home_base::HomeBase>>,
    mut feedback: Option<ResMut<crate::shop::PurchaseFeedback>>,
    ice: Option<Res<IceWorld>>,
) {
    let radius = grid.radius();
    let terrain = VolumeContact::new(&grid, ice.as_deref());
    for action in &actions.0 {
        let ActionKind::Place { kind, at, heading } = &action.kind else {
            continue;
        };
        let Some(player) = players.get(action.player).filter(|p| p.connected) else {
            if let Some(f) = feedback.as_deref_mut() {
                f.record(action, &Err::<(), _>("Spieler nicht verbunden."));
            }
            continue;
        };
        let result = check_station(
            base.as_deref(),
            &values,
            &buildings,
            &gas,
            radius,
            kind,
            *at,
        )
        .and_then(|_| {
            build_pose(
                &values,
                &buildings,
                &gas,
                radius,
                player.pose.pos,
                kind,
                *at,
                *heading,
                terrain.as_ref(),
            )
        })
        .and_then(|(price, pos, _, _)| {
            // Vorabvergleich: Ein abgelehnter Kauf soll das Konto nicht als geändert melden.
            if !heading.is_finite() {
                return Err("Ungültige Baurichtung");
            }
            if buildings.next == u32::MAX {
                return Err("Keine Gebäudenummer frei");
            }
            ledger
                .bypass_change_detection()
                .buy(action.order(), price)
                .map_err(|error| match error {
                    crate::economy::ledger::BuyError::Duplicate => "Bau bereits verbucht",
                    crate::economy::ledger::BuyError::NotEnoughMoney => "Nicht genug Teamgeld",
                    crate::economy::ledger::BuyError::InvalidPrice => "Ungültiger Baupreis",
                })?;
            ledger.set_changed();
            Ok(pos)
        });
        if let Some(f) = feedback.as_deref_mut() {
            f.record(action, &result);
        }
        match result {
            Ok(pos) => {
                let buildings = &mut *buildings;
                buildings.next += 1;
                let id = BuildingId(buildings.next);
                let building = Building {
                    id,
                    kind: *kind,
                    pos,
                    heading: tangent(pos, *heading),
                };
                buildings.all.insert(id, building);
            }
            Err(reason) if action.player == local.0 && feedback.is_none() => {
                toasts.0.push(reason.into())
            }
            Err(_) => {}
        }
    }
}

// --- Vorschau ---

#[derive(Component)]
struct Ghost {
    mode: BuildMode,
    ok: bool,
}

/// Wählt zum anvisierten Punkt den passenden Bezug.
fn choose_target(
    mode: BuildMode,
    buildings: &Buildings,
    gas: &GasNetwork,
    radius_m: f64,
    aim: DVec3,
) -> Result<BuildKind, &'static str> {
    let nearest = |fits: fn(&BuildKind) -> bool| {
        buildings
            .all
            .values()
            .filter(|b| fits(&b.kind))
            .map(|b| (surface_distance(b.pos, aim, radius_m), b.id))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id)| id)
    };
    match mode {
        BuildMode::Off => Err(""),
        BuildMode::Speicher => Ok(BuildKind::Speicher),
        BuildMode::Gasanschluss => gas
            .fields
            .iter()
            .filter(|f| (f.revealed || f.id == GasFieldId(0)) && !has_tap(buildings, f.id))
            .map(|f| (surface_distance(f.pos, aim, radius_m), f.id))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, field)| BuildKind::Gasanschluss { field })
            .ok_or("Kein freies Gasfeld bekannt"),
        BuildMode::Pipeline => nearest(is_gas_tap)
            .map(|from| BuildKind::Pipeline { from })
            .ok_or("Zuerst einen Gasanschluss bauen"),
        BuildMode::Solarzelle => nearest(|k| matches!(k, BuildKind::Speicher))
            .map(|speicher| BuildKind::Solarzelle { speicher })
            .ok_or("Zuerst einen Speicher bauen"),
    }
}

fn show_lines(hud: &mut ResMut<HudLines>, lines: [String; 3]) {
    for (key, line) in HUD_KEYS.into_iter().zip(lines) {
        if hud.0.get(key).map_or("", |old| old) != line {
            hud.set(key, line);
        }
    }
}

fn preview(
    mut commands: Commands,
    (values, grid, buildings, gas, ledger): (
        Res<Balancing>,
        Res<PlanetGrid>,
        Res<Buildings>,
        Res<GasNetwork>,
        Res<Ledger>,
    ),
    (players, local, input, keys, origin): (
        Res<Players>,
        Res<LocalPlayer>,
        Res<InputMode>,
        Res<ButtonInput<KeyCode>>,
        Res<WorldOrigin>,
    ),
    base: Option<Res<crate::game::home_base::HomeBase>>,
    art: Res<BuildingArt>,
    camera: Single<&Transform, (With<MainCamera>, Without<Ghost>)>,
    mut mode: ResMut<BuildMode>,
    mut outbox: ResMut<Outbox>,
    mut hud: ResMut<HudLines>,
    mut toasts: ResMut<Toasts>,
    mut ghosts: Query<(Entity, &Ghost, &mut AbsolutePosition, &mut Transform)>,
    mut gizmos: Gizmos,
    ice: Option<Res<IceWorld>>,
    frame: Option<Res<ControllerFrame>>,
    epoch: Option<Res<SnapshotEpoch>>,
) {
    let playing = *input == InputMode::Play;
    let pad = frame.as_ref().filter(|f| {
        f.context == ControllerContext::Build
            && epoch.as_ref().is_some_and(|e| f.current_for(local.0, e.0))
    });
    if playing
        && *mode != BuildMode::Off
        && (keys.just_pressed(KeyCode::KeyX)
            || pad.is_some_and(|f| f.pressed(ControlAction::BuildCancel)))
    {
        *mode = BuildMode::Off;
    }
    let player = players.get(local.0).map(|p| p.pose.pos);
    let (true, true, Some(player)) = (playing, *mode != BuildMode::Off, player) else {
        for (entity, ..) in &ghosts {
            commands.entity(entity).despawn();
        }
        show_lines(&mut hud, default());
        return;
    };

    let radius = grid.radius();
    let look = camera.forward().as_dvec3();
    let terrain = VolumeContact::new(&grid, ice.as_deref());
    let eye = origin.absolute(camera.translation);
    let aim = if let Some(t) = terrain.as_ref() {
        raycast(
            &DepthSurface::new(&grid, t.volume),
            eye,
            look,
            values.versorgung.baureichweite_m + 10.0,
        )
        .ok()
        .flatten()
        .filter(|hit| hit.kind == ContactKind::Surface)
        .map(|hit| hit.point)
    } else {
        aim_at_ground(eye, look, radius)
    };
    // Gasfelder rasten auch ohne Bodenpunkt ein, dann ab dem Standort.
    let target = match aim {
        None if *mode != BuildMode::Gasanschluss => Err("Auf den Boden zielen"),
        _ => choose_target(*mode, &buildings, &gas, radius, aim.unwrap_or(player)),
    }
    .and_then(|kind| {
        position_on_surface(&gas, radius, &kind, aim.unwrap_or(player), terrain.as_ref())
            .map(|pos| (kind, pos))
            .ok_or("Ungültiger Bauort")
    });
    let verdict = target.and_then(|(kind, pos)| {
        check_station(
            base.as_deref(),
            &values,
            &buildings,
            &gas,
            radius,
            &kind,
            pos,
        )?;
        let heading = if let BuildKind::Pipeline { from } = kind {
            buildings.all.get(&from).map_or(look, |a| pos - a.pos)
        } else {
            look
        };
        let pose = build_pose(
            &values,
            &buildings,
            &gas,
            radius,
            player,
            &kind,
            pos,
            heading,
            terrain.as_ref(),
        )?;
        if ledger.money < pose.0 {
            return Err("Nicht genug Geld");
        }
        Ok(pose)
    });
    let ok = verdict.is_ok();

    // Bau und Leitungsverlauf zeigen
    let mut length = None;
    let mut facing = look;
    let mut shown = false;
    if let Ok((kind, pos)) = target {
        let pos = verdict.as_ref().map_or(pos, |p| p.1);
        if let Some(from) = anchor(&kind).and_then(|id| buildings.all.get(&id)) {
            let distance = surface_distance(from.pos, pos, radius);
            length = Some(distance);
            if matches!(kind, BuildKind::Pipeline { .. }) {
                facing = pos - from.pos;
            }
            let ground = verdict.as_ref().ok().and_then(|p| p.3.as_deref());
            let steps = segment_count(distance);
            let points: Vec<_> = if let Some(path) = ground {
                let lift = if matches!(kind, BuildKind::Pipeline { .. }) {
                    PIPE_HEIGHT_M
                } else {
                    0.075
                };
                if matches!(kind, BuildKind::Pipeline { .. }) {
                    let t = terrain.as_ref().expect("volume path");
                    let normals =
                        pipe_normals(t, &t.profile().strata.fahrwerk.fundamente["pipeline"], path);
                    path.iter()
                        .zip(normals)
                        .map(|(p, n)| *p + n * lift)
                        .collect()
                } else {
                    path.iter().map(|p| *p + p.normalize() * lift).collect()
                }
            } else if terrain.is_some() {
                // Rejected route is only a dashed/red proposal, not support proof.
                vec![from.pos, pos]
            } else {
                (0..=steps)
                    .map(|i| {
                        great_circle(from.pos, pos, i as f64 / steps as f64)
                            * (radius + PIPE_HEIGHT_M)
                    })
                    .collect()
            };
            gizmos.linestrip(
                points.into_iter().map(|p| render_translation(p, origin.0)),
                if ok { GHOST_OK } else { GHOST_BAD },
            );
        }
        let up = verdict.as_ref().map_or(pos.normalize(), |p| p.2);
        let rotation = support_rotation(up, facing);
        for (entity, ghost, mut absolute, mut transform) in &mut ghosts {
            if ghost.mode == *mode && ghost.ok == ok {
                absolute.0 = pos;
                transform.rotation = rotation;
                shown = true;
            } else {
                commands.entity(entity).despawn();
            }
        }
        if !shown {
            let material = if ok { &art.ghost_ok } else { &art.ghost_bad };
            let ghost = spawn_body(&mut commands, &art, *mode, pos, rotation, Some(material));
            commands.entity(ghost).insert(Ghost { mode: *mode, ok });
        }
    } else {
        for (entity, ..) in &ghosts {
            commands.entity(entity).despawn();
        }
    }

    let supply = &values.versorgung;
    let mut title = match *mode {
        BuildMode::Off => String::new(),
        BuildMode::Gasanschluss => "Gasanschluss".into(),
        BuildMode::Pipeline => "Pipeline".into(),
        BuildMode::Speicher => "Speicher".into(),
        BuildMode::Solarzelle => "Solarzelle".into(),
    };
    let price = target
        .map(|(kind, pos)| build_price(&values, &buildings, radius, &kind, pos).unwrap_or(0.0));
    match (price, *mode) {
        (Ok(price), _) => title += &format!(" · Preis {price:.0}"),
        (Err(_), BuildMode::Pipeline) => {
            title += &format!(" · Preis {} pro m", supply.pipeline_preis_pro_m)
        }
        _ => {}
    }
    match (length, *mode) {
        (Some(m), BuildMode::Solarzelle) => {
            title += &format!(" · Kabel {m:.0} von {:.0} m", supply.kabel_max_m)
        }
        (Some(m), _) => title += &format!(" · Länge {m:.0} m"),
        _ => {}
    }
    let hint = match &verdict {
        Ok(_) => "G · Bauen",
        Err(reason) => *reason,
    };
    show_lines(&mut hud, [title, hint.into(), "X · Abbrechen".into()]);

    if keys.just_pressed(KeyCode::KeyG)
        || pad.is_some_and(|f| f.pressed(ControlAction::BuildConfirm))
    {
        match (verdict, target) {
            (Ok((_, at, _, _)), Ok((kind, _))) => {
                let heading = tangent(at, facing);
                outbox.push(ActionKind::Place { kind, at, heading });
                if !matches!(*mode, BuildMode::Pipeline | BuildMode::Solarzelle) {
                    *mode = BuildMode::Off;
                }
            }
            (Err(reason), _) | (_, Err(reason)) => toasts.0.push(reason.into()),
        }
    }
}

// --- Darstellung ---

const GHOST_OK: Color = Color::srgba(0.3, 1.0, 0.4, 0.5);
const GHOST_BAD: Color = Color::srgba(1.0, 0.25, 0.2, 0.5);

#[derive(Resource)]
struct BuildingArt {
    cube: Handle<Mesh>,
    cylinder: Handle<Mesh>,
    ring: Handle<Mesh>,
    steel: Handle<StandardMaterial>,
    pipe: Handle<StandardMaterial>,
    valve: Handle<StandardMaterial>,
    storage: Handle<StandardMaterial>,
    accent: Handle<StandardMaterial>,
    panel: Handle<StandardMaterial>,
    ghost_ok: Handle<StandardMaterial>,
    ghost_bad: Handle<StandardMaterial>,
}

/// Gezeichnete Bauten mit dem Stand, aus dem sie entstanden sind.
#[derive(Resource, Default)]
struct BuildingVisuals {
    shown: BTreeMap<BuildingId, Visual>,
    /// Nach dem Aufräumen neu abgleichen, auch wenn sich `Buildings` nicht ändert
    dirty: bool,
}

struct Visual {
    building: Building,
    anchor: Option<DVec3>,
    entities: Vec<Entity>,
}

fn load_art(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let mut solid = |color: Color| {
        materials.add(StandardMaterial {
            base_color: color,
            perceptual_roughness: 0.8,
            ..default()
        })
    };
    let steel = solid(Color::srgb(0.45, 0.48, 0.52));
    let pipe = solid(Color::srgb(0.95, 0.65, 0.15));
    let valve = solid(Color::srgb(0.85, 0.12, 0.1));
    let storage = solid(Color::srgb(0.2, 0.24, 0.32));
    let accent = solid(palette::ACCENT_TEAL);
    let panel = solid(Color::srgb(0.08, 0.16, 0.55));
    let mut ghost = |color: Color| {
        materials.add(StandardMaterial {
            base_color: color,
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        })
    };
    commands.insert_resource(BuildingArt {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        cylinder: meshes.add(Cylinder::new(1.0, 1.0)),
        ring: meshes.add(Torus::new(0.35, 0.5)),
        steel,
        pipe,
        valve,
        storage,
        accent,
        panel,
        ghost_ok: ghost(GHOST_OK),
        ghost_bad: ghost(GHOST_BAD),
    });
}

/// Lokales +Y zeigt vom Planeten weg, -Z entlang `heading`.
fn surface_rotation(pos: DVec3, heading: DVec3) -> Quat {
    support_rotation(pos.normalize(), heading)
}
fn support_rotation(up: DVec3, heading: DVec3) -> Quat {
    let forward = tangent(up, heading);
    Quat::from_mat3(&Mat3::from_cols(
        forward.cross(up).as_vec3(),
        up.as_vec3(),
        -forward.as_vec3(),
    ))
}

fn segment_count(length_m: f64) -> usize {
    (length_m / SEGMENT_M).ceil().max(1.0) as usize
}

/// Baukörper ohne Leitung. Kabel und Füllstand zeichnet `solar`. `ghost` ersetzt alle Farben.
fn spawn_body(
    commands: &mut Commands,
    art: &BuildingArt,
    mode: BuildMode,
    pos: DVec3,
    rotation: Quat,
    ghost: Option<&Handle<StandardMaterial>>,
) -> Entity {
    let at = Transform::from_xyz;
    let parts = match mode {
        BuildMode::Off => vec![],
        BuildMode::Gasanschluss => vec![
            (
                &art.cylinder,
                &art.steel,
                at(0.0, 0.15, 0.0).with_scale(Vec3::new(1.2, 0.3, 1.2)),
            ),
            (
                &art.cylinder,
                &art.pipe,
                at(0.0, 1.6, 0.0).with_scale(Vec3::new(0.35, 2.8, 0.35)),
            ),
            (
                &art.cube,
                &art.steel,
                at(0.0, 3.1, 0.0).with_scale(Vec3::new(1.0, 0.3, 1.0)),
            ),
            (
                &art.ring,
                &art.valve,
                at(0.0, 1.5, 0.5).with_rotation(Quat::from_rotation_x(std::f32::consts::FRAC_PI_2)),
            ),
        ],
        BuildMode::Pipeline => vec![
            (
                &art.cylinder,
                &art.steel,
                at(0.0, 0.5, 0.0).with_scale(Vec3::new(0.25, 1.0, 0.25)),
            ),
            (
                &art.cube,
                &art.valve,
                at(0.0, 1.1, 0.0).with_scale(Vec3::new(0.5, 0.25, 0.5)),
            ),
        ],
        BuildMode::Speicher => vec![
            (
                &art.cube,
                &art.storage,
                at(0.0, 1.0, 0.0).with_scale(Vec3::new(3.0, 2.0, 2.0)),
            ),
            (
                &art.cube,
                &art.accent,
                at(0.0, 2.05, 0.0).with_scale(Vec3::new(2.4, 0.1, 1.4)),
            ),
        ],
        BuildMode::Solarzelle => vec![
            (
                &art.cylinder,
                &art.steel,
                at(0.0, 0.6, 0.0).with_scale(Vec3::new(0.1, 1.2, 0.1)),
            ),
            (
                &art.cube,
                &art.panel,
                at(0.0, 1.3, 0.0)
                    .with_rotation(Quat::from_rotation_x(0.5))
                    .with_scale(Vec3::new(3.0, 0.1, 2.0)),
            ),
        ],
    };
    let mut root = commands.spawn((
        Name::new("Versorgungsbau"),
        AbsolutePosition(pos),
        Transform::from_rotation(rotation),
        Visibility::default(),
        DespawnOnExit(GameState::Playing),
    ));
    if let Some(slot) = building_slot(mode) {
        root.insert(slot);
    }
    if let Some(ghost_material) = ghost {
        root.insert(ModelTint(ghost_material.clone()));
    }
    root.with_children(|root| {
        for (mesh, material, transform) in parts {
            root.spawn((
                ModelFallback,
                Mesh3d(mesh.clone()),
                MeshMaterial3d(ghost.unwrap_or(material).clone()),
                transform,
            ));
        }
    });
    root.id()
}
/// Rohr entlang der Oberfläche, je Stück mit eigener absoluter Position.
fn spawn_pipe(
    commands: &mut Commands,
    art: &BuildingArt,
    (from, to): (DVec3, DVec3),
    path: Option<(&[DVec3], &[DVec3])>,
) -> Vec<Entity> {
    let radius = to.length();
    let steps = path.map_or_else(
        || segment_count(surface_distance(from, to, radius)),
        |(p, _)| p.len() - 1,
    );
    let point = |i: usize| {
        path.map_or_else(
            || great_circle(from, to, i as f64 / steps as f64) * (radius + PIPE_HEIGHT_M),
            |(p, n)| p[i] + n[i] * PIPE_HEIGHT_M,
        )
    };
    let mut entities = Vec::with_capacity(2 * steps + 1);
    // Fugen sitzen unter Hülsen. Die Solids enden vor der Segmentmitte;
    // dadurch keine koinzidenten Endflächen, auch bei geknicktem Großkreis.
    for i in 0..steps {
        let (a, b) = (point(i), point(i + 1));
        let along = b - a;
        let length = along.length() as f32;
        let gap = (length * 0.06).min(0.055);
        let unit = commands
            .spawn((
                pipe_slot(false),
                AbsolutePosition((a + b) * 0.5),
                Transform {
                    rotation: Quat::from_rotation_arc(
                        Vec3::Y,
                        along.normalize_or(DVec3::Y).as_vec3().normalize(),
                    ),
                    scale: Vec3::new(
                        PIPE_RADIUS_M,
                        (length - 2.0 * gap).max(0.005),
                        PIPE_RADIUS_M,
                    ),
                    ..default()
                },
                Visibility::Inherited,
                DespawnOnExit(GameState::Playing),
            ))
            .with_child((
                ModelFallback,
                Mesh3d(art.cylinder.clone()),
                MeshMaterial3d(art.pipe.clone()),
                Transform::IDENTITY,
            ))
            .id();
        entities.push(unit);
    }
    // Eine Hülse je innerer Verbindung, keine doppelten Hülsen an Bauknoten. Die Hülse
    // ist auf der Kugel mittig am Pfadpunkt ausgerichtet.
    for i in 1..steps {
        let pos = point(i);
        let before = point(i.saturating_sub(1));
        let after = point((i + 1).min(steps));
        let axis = (after - before)
            .normalize_or(DVec3::Y)
            .as_vec3()
            .normalize();
        let sleeve = commands
            .spawn((
                pipe_slot(true),
                AbsolutePosition(pos),
                Transform {
                    rotation: Quat::from_rotation_arc(Vec3::Y, axis),
                    scale: Vec3::new(PIPE_RADIUS_M, 0.18, PIPE_RADIUS_M),
                    ..default()
                },
                Visibility::Inherited,
                DespawnOnExit(GameState::Playing),
            ))
            .with_child((
                ModelFallback,
                Mesh3d(art.cylinder.clone()),
                MeshMaterial3d(art.steel.clone()),
                Transform::from_scale(Vec3::new(1.18, 1., 1.18)),
            ))
            .id();
        entities.push(sleeve);
    }
    // Endpoint collars follow the actual outgoing route, closing the
    // connection into the round source/junction manifold even at a bend.
    // Avoid overlaid collars on the intentionally tiny technical segments.
    let length = surface_distance(from, to, radius);
    if length > 2.0 {
        for f in [0.44 / length, 1. - 0.42 / length] {
            let (at, axis) = if path.is_some() {
                let u = (f * steps as f64).clamp(0.0, steps as f64);
                let i = (u.floor() as usize).min(steps - 1);
                let (a, b) = (point(i), point(i + 1));
                (
                    a.lerp(b, u - i as f64),
                    (b - a).normalize_or(DVec3::Z).as_vec3(),
                )
            } else {
                let at = great_circle(from, to, f) * (radius + PIPE_HEIGHT_M);
                let before = great_circle(from, to, (f - 0.0001).max(0.));
                let after = great_circle(from, to, (f + 0.0001).min(1.));
                (at, (after - before).normalize_or(DVec3::Z).as_vec3())
            };
            entities.push(
                commands
                    .spawn((
                        Name::new("Pipeline / Anschlussflansch"),
                        pipe_slot(true),
                        AbsolutePosition(at),
                        Transform {
                            rotation: Quat::from_rotation_arc(Vec3::Y, axis),
                            scale: Vec3::new(PIPE_RADIUS_M, 0.22, PIPE_RADIUS_M),
                            ..default()
                        },
                        Visibility::Inherited,
                        DespawnOnExit(GameState::Playing),
                    ))
                    .id(),
            );
        }
    }
    // Grounded load saddles at regular half-spans. Pipe axis passes through
    // the open padded cradle. Every support follows the local sphere normal,
    // including the bisector at curved segment junctions.
    let support_steps = if path.is_some() { steps } else { steps * 2 };
    for i in 1..support_steps {
        let f = i as f64 / support_steps as f64;
        let (pos, tangent, up) = if let Some((p, n)) = path {
            (
                p[i],
                (point(i + 1) - point(i - 1)).normalize_or(DVec3::Z),
                n[i],
            )
        } else {
            let up = great_circle(from, to, f);
            let before = great_circle(from, to, (f - 0.0001).max(0.));
            let after = great_circle(from, to, (f + 0.0001).min(1.));
            (up * radius, (after - before).normalize_or(DVec3::Z), up)
        };
        entities.push(
            commands
                .spawn((
                    Name::new("Pipeline / Auflager"),
                    pipe_support_slot(),
                    AbsolutePosition(pos),
                    Transform::from_rotation(support_rotation(up, tangent)),
                    Visibility::Inherited,
                    DespawnOnExit(GameState::Playing),
                ))
                .id(),
        );
    }
    entities
}
/// Gleicht die Entities mit `Buildings` ab. Unveränderte Bauten bleiben stehen.
fn draw_buildings(
    mut commands: Commands,
    buildings: Res<Buildings>,
    art: Res<BuildingArt>,
    mut visuals: ResMut<BuildingVisuals>,
    grid: Option<Res<PlanetGrid>>,
    ice: Option<Res<IceWorld>>,
) {
    let terrain = grid
        .as_deref()
        .and_then(|g| VolumeContact::new(g, ice.as_deref()));
    if !buildings.is_changed() && !visuals.dirty {
        return;
    }
    visuals.dirty = false;
    let anchor_pos = |b: &Building| {
        anchor(&b.kind)
            .and_then(|id| buildings.all.get(&id))
            .map(|a| a.pos)
    };
    visuals.shown.retain(|id, visual| {
        let keep = buildings
            .all
            .get(id)
            .is_some_and(|b| *b == visual.building && anchor_pos(b) == visual.anchor);
        if !keep {
            for &entity in &visual.entities {
                commands.entity(entity).try_despawn();
            }
        }
        keep
    });
    for (&id, building) in &buildings.all {
        if visuals.shown.contains_key(&id) {
            continue;
        }
        let pos = building.pos;
        let mode = match building.kind {
            BuildKind::Gasanschluss { .. } => BuildMode::Gasanschluss,
            BuildKind::Pipeline { .. } => BuildMode::Pipeline,
            BuildKind::Speicher => BuildMode::Speicher,
            BuildKind::Solarzelle { .. } => BuildMode::Solarzelle,
        };
        let up = terrain
            .as_ref()
            .and_then(|c| {
                let spec = &c.profile().strata.fahrwerk.fundamente[foundation_key(&building.kind)];
                support_frame(c, spec, pos, building.heading).map(|f| f.normal)
            })
            .unwrap_or_else(|| pos.normalize());
        let rotation = support_rotation(up, building.heading);
        let mut entities = vec![spawn_body(&mut commands, &art, mode, pos, rotation, None)];
        commands.entity(entities[0]).insert(BuildingVisualId(id));
        let anchor = anchor_pos(building);
        if let (BuildMode::Pipeline, Some(from)) = (mode, anchor) {
            if let Some(t) = terrain.as_ref() {
                if let Ok(path) = connection_ground_path(t, from, pos, false) {
                    let normals = pipe_normals(
                        t,
                        &t.profile().strata.fahrwerk.fundamente["pipeline"],
                        &path,
                    );
                    entities.extend(spawn_pipe(
                        &mut commands,
                        &art,
                        (from, pos),
                        Some((&path, &normals)),
                    ));
                }
            } else {
                entities.extend(spawn_pipe(&mut commands, &art, (from, pos), None));
            }
        }
        // Condensation follows the actual building flow even though segments,
        // collars and supports are independent, absolute-positioned roots.
        // Keep BuildingVisualId on the single instrument owner only.
        if matches!(mode, BuildMode::Gasanschluss | BuildMode::Pipeline) {
            for &entity in &entities {
                commands
                    .entity(entity)
                    .insert(crate::models::wear::WearPipeOwner(id));
            }
        }
        let visual = Visual {
            building: building.clone(),
            anchor,
            entities,
        };
        visuals.shown.insert(id, visual);
    }
}

/// Die Entities entfernt `DespawnOnExit`.
fn leave_round(
    mut visuals: ResMut<BuildingVisuals>,
    mut mode: ResMut<BuildMode>,
    mut hud: ResMut<HudLines>,
) {
    visuals.shown.clear();
    visuals.dirty = true;
    *mode = BuildMode::Off;
    for key in HUD_KEYS {
        hud.clear(key);
    }
}

pub struct PlacementPlugin;

impl Plugin for PlacementPlugin {
    fn build(&self, app: &mut App) {
        app.replicate::<Buildings>("bauten")
            .init_resource::<BuildMode>()
            .init_resource::<BuildingVisuals>()
            .add_systems(Startup, load_art)
            .add_systems(FixedUpdate, place_buildings.in_set(SimSet::Systems))
            .add_systems(
                Update,
                (preview, draw_buildings).run_if(in_state(GameState::Playing)),
            )
            .add_systems(OnExit(GameState::Playing), leave_round);
    }
}

#[cfg(test)]
mod volume_foundations {
    use super::*;
    use crate::{
        planet::excavation::VolumeHit, tools::thermal, vehicles::terrain_contact::GroundSample,
    };
    use bevy::ecs::system::RunSystemOnce;

    #[test]
    fn host_refuses_ice_foundation_then_books_actual_bed_once_after_guest_thaw() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let radius = grid.radius();
        let ice = thermal::fixture_volume_ice(&values, &grid);
        let up = thermal::fixture_work_direction(&ice, &grid, 24.0);
        let heading = up.any_orthonormal_vector();
        let at = up * radius;
        let mut ledger = Ledger::default();
        ledger.money = 1_000_000.0;
        let action = Action {
            player: PlayerId::HOST,
            seq: 1,
            kind: ActionKind::Place {
                kind: BuildKind::Speicher,
                at,
                heading,
            },
        };
        let mut players = Players::default();
        players.join(
            PlayerId::HOST,
            PlayerPose {
                pos: at,
                look: heading,
            },
        );
        let mut w = World::new();
        w.insert_resource(values);
        w.insert_resource(grid);
        w.insert_resource(ice);
        w.insert_resource(ledger);
        w.insert_resource(players);
        w.init_resource::<GasNetwork>();
        w.init_resource::<Buildings>();
        w.init_resource::<Toasts>();
        w.init_resource::<LocalPlayer>();
        w.insert_resource(TickActions(vec![action.clone()]));
        w.run_system_once(place_buildings).unwrap();
        assert!(w.resource::<Buildings>().all.is_empty());
        assert_eq!(w.resource::<Ledger>().money, 1_000_000.0);
        // Actual confirmed partner melt, ordinary production ship profile;
        // no edited ground cells, balance or foundation to make the test pass.
        w.resource_scope(|w, mut i: Mut<IceWorld>| {
            w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                let v = i.volume_mut().unwrap();
                let thermal =
                    thermal::vehicle_hit(&v.profile, "raumschiff", std::f64::consts::PI * 9.0)
                        .unwrap();
                let hit = VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::GUEST),
                        shape: HitShape::Disc {
                            center: up,
                            radius_m: 3.0,
                        },
                        max_area_m2: None,
                        thermal: Some(thermal),
                    },
                    thermal,
                };
                v.process(
                    w.resource::<PlanetGrid>(),
                    w.resource::<Balancing>(),
                    &mut ledger,
                    &[hit],
                )
                .unwrap();
            });
        });
        let before = w.resource::<Ledger>().money;
        let price = w.resource::<Balancing>().versorgung.speicher_preis;
        w.resource_mut::<TickActions>().0 = vec![action.clone(), action];
        w.run_system_once(place_buildings).unwrap();
        let buildings = w.resource::<Buildings>();
        assert_eq!(buildings.all.len(), 1);
        let building = buildings.all.values().next().unwrap();
        let bed = w
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .sample(w.resource::<PlanetGrid>(), up)
            .unwrap()
            .ground_radius_m;
        assert!((building.pos.length() - bed).abs() < 0.0001);
        assert!(building.pos.length() < radius);
        assert!((w.resource::<Ledger>().money - (before - price)).abs() < 1e-7);
    }

    /// Deterministic analytic landform to exercise a depression independently
    /// of terrain generator seed. The exact support solver is the production
    /// solver; no GPU/visual or natural gameplay claim is made by this test.
    struct Valley {
        wet: bool,
    }
    impl ContactSurface for Valley {
        fn reference_radius_m(&self) -> f64 {
            1000.0
        }
        fn sample_step_m(&self) -> f64 {
            0.0125
        }
        fn sample(&self, dir: DVec3) -> Option<GroundSample> {
            let x = dir.x * 1000.;
            let y = 1000.0 - 1.0 * (1.0 - (x / 12.0).powi(2)).max(0.0);
            Some(GroundSample {
                terrain_radius_m: y,
                water_radius_m: if self.wet && x.abs() < 3.0 {
                    Some(1000.)
                } else {
                    None
                },
                cleared: true,
            })
        }
    }
    #[test]
    fn supported_pipeline_follows_depression_and_rejects_wet_saddles() {
        let vals = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(vals.welt.radius_m as f64, vals.welt.hex_ziel_m2);
        let ice = thermal::fixture_volume_ice(&vals, &grid);
        let cfg = &ice.volume().unwrap().profile.strata.fahrwerk;
        let spec = &cfg.fundamente["pipeline"];
        let at = |m: f64| -> DVec3 {
            DVec3::new(m / 1000., (1. - (m / 1000.).powi(2)).sqrt(), 0.) * 1000.
        };
        let points = supported_path(&Valley { wet: false }, spec, 3.0, at(-12.), at(12.)).unwrap();
        assert!(points.len() >= 9);
        assert!(
            points.iter().any(|p| p.length() < 999.1),
            "pipe must follow the actual valley rather than float across reference sphere"
        );
        for p in &points[1..points.len() - 1] {
            let actual = Valley { wet: false }
                .sample(p.normalize())
                .unwrap()
                .terrain_radius_m;
            assert!((p.length() - actual).abs() < 0.025);
        }
        assert!(supported_path(&Valley { wet: true }, spec, 3.0, at(-12.), at(12.)).is_err());
    }

    #[test]
    fn real_generated_dry_depression_pipe_has_supported_uncrossed_chords() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let grid = PlanetGrid::new(values.welt.radius_m as f64, values.welt.hex_ziel_m2);
        let r = grid.radius();
        let mut ice = thermal::fixture_volume_ice(&values, &grid);
        // Search the actual deterministic bed for a gentle local depression;
        // don't invent a convenient analytic valley for this second test.
        let v = ice.volume().unwrap();
        let survey = VolumeContact::new(&grid, Some(&ice)).unwrap();
        let sea = r + v.profile.strata.relief.kueste_hoehe_m;
        let mut chosen = None;
        'site: for hex in grid.ids() {
            let center = grid.center(hex);
            let east = center.any_orthonormal_vector();
            let north = center.cross(east);
            if v.relief.start_weight(center).unwrap() > 0.0 {
                continue;
            }
            for k in 0..8 {
                let a = k as f64 * std::f64::consts::TAU / 8.;
                let heading = east * a.cos() + north * a.sin();
                let point = |m: f64| crate::tools::use_tool::travel(center, heading, m, r);
                let heights = (-6..=6)
                    .map(|m| v.relief.ground_radius(point(f64::from(m))).unwrap())
                    .collect::<Vec<_>>();
                if heights.iter().any(|h| *h < sea + 0.4)
                    || heights.windows(2).any(|p| (p[1] - p[0]).abs() > 0.1)
                {
                    continue;
                }
                if heights[6] + 0.035 < heights[0].min(heights[12]) {
                    // A dry longitudinal depression may still have an
                    // unacceptable cross-slope on a saddle. Survey exactly
                    // those model support planes, including every interior
                    // node, before selecting a legitimate construction site.
                    let (from, to) = (point(-6.), point(6.));
                    let Some(path) = survey_connection(
                        &survey,
                        from,
                        to,
                        to - from,
                        "pipeline",
                        "pipeline",
                        false,
                    ) else {
                        continue;
                    };
                    let high = path[0].length().min(path.last().unwrap().length());
                    if !path.iter().any(|p| p.length() + 0.02 < high)
                        || !path.iter().any(|p| p.length() < heights[6] + 0.025)
                    {
                        continue;
                    }
                    chosen = Some((from, to, point(-7.5), point(7.5), heights[6]));
                    break 'site;
                }
            }
        }
        let (from, to, work_from, work_to, low) =
            chosen.expect("seed 42 contains a dry gently sloping local depression");
        let mut ledger = Ledger::default();
        let v = ice.volume_mut().unwrap();
        // Stress setup: same ordinary fictional plasma heat profile, bundled
        // to expose the full route in one actual E97 transaction instead of
        // simulating hundreds of repetitive passes through hard materials.
        let thermal = thermal::vehicle_hit(&v.profile, "raumschiff", 15.0 * 3.0 * 4096.0).unwrap();
        let hit = VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::GUEST),
                shape: HitShape::Lane {
                    from: work_from,
                    to: work_to,
                    width_m: 3.0,
                },
                thermal: Some(thermal),
                max_area_m2: None,
            },
            thermal,
        };
        let (report, _) = v.process(&grid, &values, &mut ledger, &[hit]).unwrap();
        assert!(!report.deltas.is_empty());
        let contact = VolumeContact::new(&grid, Some(&ice)).unwrap();
        let spec = &contact.profile().strata.fahrwerk.fundamente["pipeline"];
        let start = foundation_frame(&contact, spec, from, to - from).unwrap();
        let end = foundation_frame(&contact, spec, to, to - from).unwrap();
        let path =
            connection_ground_path(&contact, from * start.radius_m, to * end.radius_m, false)
                .unwrap();
        assert!(
            path.iter()
                .any(|p| p.length() + 0.02 < start.radius_m.min(end.radius_m))
        );
        assert!(path.iter().any(|p| p.length() < low + 0.025));
        for p in &path {
            let bed = contact.volume.sample(&grid, p.normalize()).unwrap();
            assert_eq!(bed.remaining_m, 0.0);
            assert!((p.length() - bed.ground_radius_m).abs() < 0.025);
        }
        println!(
            "E109 actual natural pipe: {} grounded nodes, depression {:.3}m",
            path.len(),
            start.radius_m.min(end.radius_m) - low
        );
    }
}
