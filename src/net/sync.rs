//! Snapshot, Deltas und Wiedereinstieg. STUB – Umsetzung in E11.

use bevy::prelude::*;

/// Lokaler Verbindungsstand für die Oberfläche.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub enum NetStatus {
    #[default]
    Offline,
    /// Host wartet auf den Gast
    Waiting,
    Connecting,
    Connected,
    Lost(String),
}

/// Aufträge aus dem Menü (E12) an die Verbindung (E11).
#[derive(Resource, Default)]
pub struct NetRequests(pub Vec<NetRequest>);

#[derive(Clone, Debug, PartialEq)]
pub enum NetRequest {
    Host {
        port: u16,
    },
    Join {
        address: String,
        code: String,
    },
    NewInvite,
    /// Verbindung schließen und zurück ins Menü
    Leave,
}

/// Anzeigewerte des Hosts für das Menü.
#[derive(Resource, Clone, Debug, Default)]
pub struct HostInfo {
    pub port: Option<u16>,
    pub code: Option<String>,
}

pub struct SyncPlugin;

impl Plugin for SyncPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NetStatus>()
            .init_resource::<NetRequests>()
            .init_resource::<HostInfo>();
    }
}
