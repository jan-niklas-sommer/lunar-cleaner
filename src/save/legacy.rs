//! Format 1 verwendete Postcard-Structs in genau dieser Feldreihenfolge.
//! Alte Welt- und Wirtschaftswerte bleiben erhalten, nur neu eingeführte
//! Bewegungseigenschaften erhalten die ausgelieferten Standardwerte.
use super::format_v4::SaveSnapshot;
use crate::{
    balancing::*,
    session::{PlayerState, Players, types::*},
};
use bevy::math::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Serialize, Deserialize)]
struct LegacyMovement {
    gehtempo_m_pro_s: f64,
    sprinttempo_m_pro_s: f64,
    augenhoehe_m: f64,
    interaktion_m: f64,
}
#[derive(Clone, Serialize, Deserialize)]
struct LegacyBalancing {
    welt: WorldSettings,
    wirtschaft: EconomySettings,
    bewegung: LegacyMovement,
    werkzeuge: BTreeMap<String, ToolSettings>,
    projektile: BTreeMap<String, ProjectileSettings>,
    upgrades: UpgradeSettings,
    fahrzeuge: BTreeMap<String, VehicleSettings>,
    versorgung: SupplySettings,
    automatisierung: AutomationSettings,
}
#[derive(Serialize, Deserialize)]
struct LegacySnapshot {
    protocol: u32,
    seq: u64,
    you: PlayerId,
    balancing: LegacyBalancing,
    ice: Vec<u8>,
    states: Vec<StateBlob>,
}
#[derive(Serialize, Deserialize)]
struct LegacyPlayer {
    id: PlayerId,
    connected: bool,
    pose: PlayerPose,
    tool: String,
    using_tool: bool,
    aim_from: DVec3,
    aim: DVec3,
    vehicle: Option<VehicleId>,
}
#[derive(Serialize, Deserialize)]
struct LegacyPlayers(Vec<LegacyPlayer>);
/// Exact version-2 Postcard schema. Keep this explicit: appending fields to
/// Balancing changes the binary format even with Serde defaults.
#[derive(Clone, Serialize, Deserialize)]
struct V2Balancing {
    welt: WorldSettings,
    wirtschaft: EconomySettings,
    bewegung: MovementSettings,
    werkzeuge: BTreeMap<String, ToolSettings>,
    projektile: BTreeMap<String, ProjectileSettings>,
    upgrades: UpgradeSettings,
    fahrzeuge: BTreeMap<String, VehicleSettings>,
    versorgung: SupplySettings,
    automatisierung: AutomationSettings,
}
#[derive(Serialize, Deserialize)]
struct V2Snapshot {
    protocol: u32,
    seq: u64,
    you: PlayerId,
    balancing: V2Balancing,
    ice: Vec<u8>,
    states: Vec<StateBlob>,
}
/// Exact V3 disk DTO. This no longer aliases the live network GameSnapshot;
/// later wire version bumps cannot invalidate a historical area save.
#[derive(Clone, Serialize, Deserialize)]
struct V3Balancing {
    welt: WorldSettings,
    wirtschaft: EconomySettings,
    bewegung: MovementSettings,
    werkzeuge: BTreeMap<String, ToolSettings>,
    projektile: BTreeMap<String, ProjectileSettings>,
    upgrades: UpgradeSettings,
    fahrzeuge: BTreeMap<String, VehicleSettings>,
    versorgung: SupplySettings,
    automatisierung: AutomationSettings,
    strassenantrieb: BTreeMap<String, RoadSettings>,
    jetpack: JetpackSettings,
    homebase: crate::game::home_base::HomeBaseSettings,
}
#[derive(Serialize, Deserialize)]
struct V3Snapshot {
    protocol: u32,
    seq: u64,
    you: PlayerId,
    balancing: V3Balancing,
    ice: Vec<u8>,
    states: Vec<StateBlob>,
}

pub fn migrate_v3(data: &[u8]) -> Result<SaveSnapshot, String> {
    let (old, tail): (V3Snapshot, _) = postcard::take_from_bytes(data)
        .map_err(|e| format!("Spielstandformat 3 beschädigt: {e}"))?;
    if !tail.is_empty() || old.protocol != 3 || old.you != PlayerId::HOST || old.seq != 0 {
        return Err("Spielstandformat 3 ist nicht dieser Host-Spielstand.".into());
    }
    let b = old.balancing;
    let values = Balancing {
        welt: b.welt,
        wirtschaft: b.wirtschaft,
        bewegung: b.bewegung,
        werkzeuge: b.werkzeuge,
        projektile: b.projektile,
        upgrades: b.upgrades,
        fahrzeuge: b.fahrzeuge,
        versorgung: b.versorgung,
        automatisierung: b.automatisierung,
        strassenantrieb: b.strassenantrieb,
        jetpack: b.jetpack,
        homebase: b.homebase,
    };
    Ok(SaveSnapshot::surface(values, old.ice, old.states))
}

fn bundled_defaults() -> Result<Balancing, String> {
    Balancing::parse(include_str!("../../assets/balancing.toml"))
        .map_err(|e| format!("Mitgelieferte Standardwerte: {e}"))
}
pub fn migrate_v2(data: &[u8]) -> Result<SaveSnapshot, String> {
    let (old, tail): (V2Snapshot, _) = postcard::take_from_bytes(data)
        .map_err(|e| format!("Spielstandformat 2 beschädigt: {e}"))?;
    if !tail.is_empty() || old.protocol != 2 || old.you != PlayerId::HOST || old.seq != 0 {
        return Err("Spielstandformat 2 ist nicht dieser Host-Spielstand.".into());
    }
    let b = old.balancing;
    let values = Balancing {
        welt: b.welt,
        wirtschaft: b.wirtschaft,
        bewegung: b.bewegung,
        werkzeuge: b.werkzeuge,
        projektile: b.projektile,
        upgrades: b.upgrades,
        fahrzeuge: b.fahrzeuge,
        versorgung: b.versorgung,
        automatisierung: b.automatisierung,
        ..bundled_defaults()?
    };
    Ok(SaveSnapshot::surface(values, old.ice, old.states))
}

#[cfg(test)]
pub fn encode_v2(snapshot: &SaveSnapshot) -> Vec<u8> {
    let b = &snapshot.balancing;
    postcard::to_stdvec(&V2Snapshot {
        protocol: 2,
        seq: 0,
        you: PlayerId::HOST,
        balancing: V2Balancing {
            welt: b.welt.clone(),
            wirtschaft: b.wirtschaft.clone(),
            bewegung: b.bewegung.clone(),
            werkzeuge: b.werkzeuge.clone(),
            projektile: b.projektile.clone(),
            upgrades: b.upgrades.clone(),
            fahrzeuge: b.fahrzeuge.clone(),
            versorgung: b.versorgung.clone(),
            automatisierung: b.automatisierung.clone(),
        },
        ice: snapshot
            .surface_ice()
            .expect("legacy test uses area mode")
            .to_vec(),
        states: snapshot
            .states
            .iter()
            .filter(|s| s.key != "homebase" && s.key != "jetpacks")
            .cloned()
            .collect(),
    })
    .unwrap()
}
pub fn migrate(data: &[u8]) -> Result<SaveSnapshot, String> {
    let (old, tail): (LegacySnapshot, _) = postcard::take_from_bytes(data)
        .map_err(|e| format!("Spielstandformat 1 beschädigt: {e}"))?;
    if !tail.is_empty() || old.protocol != 1 || old.you != PlayerId::HOST || old.seq != 0 {
        return Err("Spielstandformat 1 ist nicht dieser Host-Spielstand.".into());
    }
    let b = old.balancing;
    let m = b.bewegung;
    let mut values = Balancing {
        welt: b.welt,
        wirtschaft: b.wirtschaft,
        bewegung: MovementSettings {
            gehtempo_m_pro_s: m.gehtempo_m_pro_s,
            sprinttempo_m_pro_s: m.sprinttempo_m_pro_s,
            augenhoehe_m: m.augenhoehe_m,
            interaktion_m: m.interaktion_m,
            sprung_hoehe_m: 0.9,
            schwerkraft_m_pro_s2: 9.81,
            sprung_puffer_s: 0.12,
            boden_beschleunigung_m_pro_s2: 30.,
            boden_bremse_m_pro_s2: 40.,
            luft_beschleunigung_m_pro_s2: 7.,
            schrittweite_m: 1.55,
            sprint_schrittweite_m: 2.2,
        },
        werkzeuge: b.werkzeuge,
        projektile: b.projektile,
        upgrades: b.upgrades,
        fahrzeuge: b.fahrzeuge,
        versorgung: b.versorgung,
        automatisierung: b.automatisierung,
        ..bundled_defaults()?
    };
    if let Some(tool) = values.werkzeuge.get_mut("feuerstock")
        && tool.intervall_s.is_none()
    {
        tool.intervall_s = Some(LEGACY_STRIKE_INTERVAL_S);
    }
    let mut states = old.states;
    let players = states
        .iter_mut()
        .find(|s| s.key == "spieler")
        .ok_or("Spielstandformat 1: Spieler fehlen")?;
    let (prior, tail): (LegacyPlayers, _) =
        postcard::take_from_bytes(&players.data).map_err(|e| format!("Alte Spieler: {e}"))?;
    if !tail.is_empty() {
        return Err("Alte Spielerdaten sind unvollständig".into());
    }
    let players_new = Players(
        prior
            .0
            .into_iter()
            .map(|p| PlayerState {
                id: p.id,
                connected: p.connected,
                pose: p.pose,
                tool: p.tool,
                using_tool: false,
                aim_from: p.aim_from,
                aim: p.aim,
                vehicle: p.vehicle,
                motion: MotionState::default(),
            })
            .collect(),
    );
    players.data = postcard::to_stdvec(&players_new).map_err(|e| e.to_string())?;
    Ok(SaveSnapshot::surface(values, old.ice, states))
}

#[cfg(test)]
pub fn encode_legacy(snapshot: &SaveSnapshot) -> Vec<u8> {
    let b = &snapshot.balancing;
    let m = &b.bewegung;
    let mut tools = b.werkzeuge.clone();
    tools.get_mut("feuerstock").unwrap().intervall_s = None;
    let mut states: Vec<_> = snapshot
        .states
        .iter()
        .filter(|s| s.key != "homebase" && s.key != "jetpacks")
        .cloned()
        .collect();
    let blob = states.iter_mut().find(|s| s.key == "spieler").unwrap();
    let players: Players = postcard::from_bytes(&blob.data).unwrap();
    blob.data = postcard::to_stdvec(&LegacyPlayers(
        players
            .0
            .into_iter()
            .map(|p| LegacyPlayer {
                id: p.id,
                connected: p.connected,
                pose: p.pose,
                tool: p.tool,
                using_tool: p.using_tool,
                aim_from: p.aim_from,
                aim: p.aim,
                vehicle: p.vehicle,
            })
            .collect(),
    ))
    .unwrap();
    postcard::to_stdvec(&LegacySnapshot {
        protocol: 1,
        seq: 0,
        you: PlayerId::HOST,
        balancing: LegacyBalancing {
            welt: b.welt.clone(),
            wirtschaft: b.wirtschaft.clone(),
            bewegung: LegacyMovement {
                gehtempo_m_pro_s: m.gehtempo_m_pro_s,
                sprinttempo_m_pro_s: m.sprinttempo_m_pro_s,
                augenhoehe_m: m.augenhoehe_m,
                interaktion_m: m.interaktion_m,
            },
            werkzeuge: tools,
            projektile: b.projektile.clone(),
            upgrades: b.upgrades.clone(),
            fahrzeuge: b.fahrzeuge.clone(),
            versorgung: b.versorgung.clone(),
            automatisierung: b.automatisierung.clone(),
        },
        ice: snapshot
            .surface_ice()
            .expect("legacy test uses area mode")
            .to_vec(),
        states,
    })
    .unwrap()
}
