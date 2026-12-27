//! Gemeinsame Datentypen. Unabhängig von Renderer, Transport und Raster.
//!
//! Positionen sind immer relativ zum Planetenmittelpunkt in Metern (f64).
//! `dir` bezeichnet Einheitsvektoren vom Mittelpunkt zur Oberfläche.
//! Übertragen wird mit postcard: kein `flatten`, `untagged` oder `skip`.

use bevy::math::DVec3;
use serde::{Deserialize, Serialize};

macro_rules! id {
    ($(#[$doc:meta] $name:ident($inner:ty);)*) => {$(
        #[$doc]
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub struct $name(pub $inner);
    )*};
}

id! {
    /// Stabile Spielerkennung. Host ist 0, Gast ist 1.
    PlayerId(u8);
    /// Feldnummer aus `PlanetGrid`.
    HexId(u32);
    /// Versorgungsbau.
    BuildingId(u32);
    /// Fahrzeug.
    VehicleId(u32);
    /// Roboter.
    RobotId(u32);
    /// Gasfeld.
    GasFieldId(u32);
}

impl PlayerId {
    pub const HOST: Self = Self(0);
    pub const GUEST: Self = Self(1);
}

/// Eindeutige Auftragskennung für Käufe: jede Action bucht höchstens einmal.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct OrderId {
    pub player: PlayerId,
    pub seq: u32,
}

/// Standort (Füße) und Blickrichtung (Einheitsvektor).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerPose {
    pub pos: DVec3,
    pub look: DVec3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Category {
    Werkzeug,
    Fahrzeug,
    Roboter,
    Helfer,
    Ausruestung,
}

/// Artikel im Katalog. `key` ist der TOML-Schlüssel.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ItemKey {
    pub category: Category,
    pub key: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum BuildKind {
    /// Anschluss auf einem aufgedeckten Gasfeld.
    Gasanschluss { field: GasFieldId },
    /// Leitung ab einem Anschluss oder Leitungsende bis zum Bauort.
    Pipeline { from: BuildingId },
    /// Stationärer Akku.
    Speicher,
    /// Solarzelle, angeschlossen an einen Speicher.
    Solarzelle { speicher: BuildingId },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum UpgradePath {
    Breite,
    Tempo,
}

/// Steuerwunsch für ein Fahrzeug, von Spielern und Helfern gleich genutzt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DriveIntent {
    /// -1 rückwärts bis 1 vorwärts
    pub throttle: f32,
    /// -1 links bis 1 rechts
    pub steer: f32,
    /// -1 sinken bis 1 steigen (nur Flieger)
    pub climb: f32,
    /// Auftaugerät an
    pub work: bool,
    /// Raumschiff: gewünschter Flugmodus (sonst Schwebemodus)
    pub fly: bool,
}

/// Dauerwunsch zu Fuß. Position/Höhe werden niemals vom Client vorgegeben.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WalkIntent {
    pub forward: f32,
    pub strafe: f32,
    pub sprint: bool,
    pub look: DVec3,
    /// Falscher Eingabemodus / Fokusverlust: keine gespeicherten Sprungwünsche.
    pub enabled: bool,
}

/// Bestätigte Bewegung und monotone Ereigniszähler, auch in Snapshot/Deltas.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionState {
    pub velocity: DVec3,
    pub vertical_m_s: f64,
    pub grounded: bool,
    pub sprinting: bool,
    pub step_seq: u32,
    pub jump_seq: u32,
    pub land_seq: u32,
    pub land_speed_m_s: f64,
}

impl Default for MotionState {
    fn default() -> Self {
        Self {
            velocity: DVec3::ZERO,
            vertical_m_s: 0.0,
            grounded: true,
            sprinting: false,
            step_seq: 0,
            jump_seq: 0,
            land_seq: 0,
            land_speed_m_s: 0.0,
        }
    }
}

impl MotionState {
    pub fn reset(&mut self) {
        self.velocity = DVec3::ZERO;
        self.vertical_m_s = 0.0;
        self.grounded = true;
        self.sprinting = false;
        self.land_speed_m_s = 0.0;
    }
}

/// Wunsch eines Spielers. Nur der Host entscheidet über die Wirkung.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Action {
    pub player: PlayerId,
    /// Fortlaufende Eingabenummer je Spieler
    pub seq: u32,
    pub kind: ActionKind,
}

impl Action {
    pub fn order(&self) -> OrderId {
        OrderId {
            player: self.player,
            seq: self.seq,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ActionKind {
    // Dauerzustände: nur der jeweils neueste Wert zählt.
    Pose(PlayerPose),
    /// Werkzeug gehalten oder losgelassen; `from`/`aim` = Auge und Zielrichtung.
    UseTool {
        active: bool,
        from: DVec3,
        aim: DVec3,
    },
    Drive(DriveIntent),
    // Einzelaufträge
    SelectTool(String),
    /// Zuständig: Werkzeug → shop, Fahrzeug → vehicles::fleet,
    /// Roboter → automation::robots, Helfer → automation::drivers.
    /// `at` = Wunschort (Oberfläche) für aufzustellende Artikel.
    Buy {
        item: ItemKey,
        at: DVec3,
    },
    Place {
        kind: BuildKind,
        at: DVec3,
        heading: DVec3,
    },
    EnterVehicle(VehicleId),
    ExitVehicle,
    Upgrade {
        vehicle: VehicleId,
        path: UpgradePath,
    },
    AssignRobot {
        robot: RobotId,
        hex: Option<HexId>,
    },
    /// Freien Helfer auf ein Fahrzeug setzen (hex) oder abberufen (None).
    AssignDriver {
        vehicle: VehicleId,
        hex: Option<HexId>,
    },
    /// Wunsch für die autoritative Laufsteuerung, neueste Eingabe gewinnt.
    Walk(WalkIntent),
    /// Eine Tastendruckflanke, nie ein dauerhaft gehaltener Sprung.
    Jump,
    /// Gemeinsame Markierung eines Bodenpunkts.
    Ping {
        direction: DVec3,
    },
    /// Neuester Haltewunsch der Sprungtaste; die Sprungflanke bleibt separat.
    JetpackHeld(bool),
    /// Typed campaign research target, appended to preserve existing action tags.
    ResearchPurchase {
        target: crate::economy::research::ResearchNode,
    },
    ContextPing {
        direction: DVec3,
        intent: crate::player::coop_gestures::TaskIntent,
    },
    CoopGesture {
        command: crate::player::coop_gestures::CoopCommand,
    },
    VehicleCustomization {
        command: crate::vehicles::upgrade_runtime::VehicleCustomizationCommand,
    },
    /// Existing host-authenticated, discrete orbit strategy request.
    Dispatch {
        request: crate::automation::dispatch::DispatchRequest,
    },
    /// Existing host-authenticated discrete paid station request.
    WorkshopPurchase { target: crate::models::base_workshop::StationStage },
    Hangar { command: crate::game::base_hangar::HangarCommand },
    /// E162 append only. Authenticated actor comes from Action, not payload.
    Sandbox { command: crate::game::sandbox::Command },
}

impl ActionKind {
    pub fn is_continuous(&self) -> bool {
        matches!(
            self,
            Self::Pose(_)
                | Self::UseTool { .. }
                | Self::Drive(_)
                | Self::Walk(_)
                | Self::JetpackHeld(_)
        )
    }
}

/// Wer einen Treffer verursacht hat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Cause {
    Player(PlayerId),
    Vehicle(VehicleId),
    Robot(RobotId),
    /// Entwicklungsoption
    Dev,
    /// A genuine, frozen host-owned fictional geological source. Appended;
    /// never a client action, player alias or developer probe.
    Natural(crate::planet::reactions::SourceId),
}

/// Form auf der Oberfläche; alle Punkte sind Einheitsvektoren.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum HitShape {
    Disc {
        center: DVec3,
        radius_m: f64,
    },
    /// Bahn mit geraden Enden entlang des Großkreises
    Lane {
        from: DVec3,
        to: DVec3,
        width_m: f64,
    },
    /// Kegel von der Spitze bis zum Ende, dort `end_width_m` breit
    Cone {
        apex: DVec3,
        to: DVec3,
        end_width_m: f64,
    },
}

/// Angeforderter Treffer. Was wirklich neu frei wird, steht im [`ThawDelta`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurfaceHit {
    pub cause: Cause,
    pub shape: HitShape,
    /// Höchstens so viel NEUE Fläche freilegen, vom Ausgangspunkt
    /// (Mitte / `from` / `apex`) her. `None` = ganze Form.
    pub max_area_m2: Option<f64>,
    /// Authoritative local heat offer; old area protocol never serializes it.
    #[serde(skip)]
    pub thermal: Option<crate::tools::thermal::ThermalHit>,
}

/// Tatsächlich neue Fläche je Feld und Verursacher. E06 erzeugt, E07 bezahlt einmal.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThawDelta {
    pub hex: HexId,
    pub cause: Cause,
    pub direct_m2: f64,
    /// Automatisch ergänzter Rest beim Abschluss
    pub auto_m2: f64,
    /// Genau einmal je Feld wahr
    pub completed: bool,
    /// Neuer Gesamtstand des Feldes, ungerundet
    pub hex_thawed_m2: f64,
}

/// Kodierter Stand einer replizierten Ressource.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StateBlob {
    pub key: String,
    pub data: Vec<u8>,
}

/// Vollständiger Host-Stand bei Beitritt oder nach einer Lücke.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameSnapshot {
    pub protocol: u32,
    /// Letztes bereits enthaltenes Delta
    pub seq: u64,
    pub you: PlayerId,
    pub balancing: crate::balancing::Balancing,
    pub ice: Vec<u8>,
    pub states: Vec<StateBlob>,
}

/// Nummerierte Folgeänderung. `hits` in Reihenfolge, damit der Gast dieselbe
/// Spur nachzeichnet; maßgeblich für Fläche und Abschluss ist `thaw`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WorldDelta {
    pub seq: u64,
    pub hits: Vec<SurfaceHit>,
    pub thaw: Vec<ThawDelta>,
    pub states: Vec<StateBlob>,
}
