//! Lokale, nicht replizierte Klangaufträge. Weltaktionen werden aus dem
//! bestätigten Simulationszustand abgeleitet, UI aus dem lokalen Widgetsignal.
use crate::session::types::PlayerId;
use bevy::{math::DVec3, prelude::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiSound {
    Focus,
    Activate,
    Back,
    Reject,
    Purchase,
    ConnectionError,
}
#[derive(Clone, Copy, Debug)]
pub enum AudioEvent {
    Ui(UiSound),
    Step {
        player: PlayerId,
        pos: DVec3,
        ice: bool,
    },
    Jump {
        player: PlayerId,
        pos: DVec3,
    },
    Land {
        player: PlayerId,
        pos: DVec3,
        speed: f64,
    },
}
#[derive(Resource, Default)]
pub struct AudioEvents(pub Vec<AudioEvent>);

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioSet {
    Collect,
    Mix,
}
