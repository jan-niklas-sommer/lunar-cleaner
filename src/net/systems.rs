//! Überträgt alle mit `app.replicate::<T>("name")` angemeldeten Zustände.
//!
//! Shop, Bauten, Fahrzeuge und Roboter brauchen hier keinen eigenen Eintrag:
//! `replicate` genügt für Snapshot und Delta, ihre `Action`-Aufträge kommen beim
//! Host über `Inbox` in `TickActions` an.

use crate::session::{Replication, types::StateBlob};
use bevy::{ecs::change_detection::Tick, prelude::*};
use std::collections::BTreeMap;

/// Zustände mit laufend wechselnden Positionen oder Füllständen. Sie gehen
/// höchstens jeden zweiten Tick raus (15 Hz), alle anderen sofort.
const STREAMED: [&str; 5] = ["spieler", "flotte", "roboter", "projektile", "strom"];
const STREAM_EVERY: u32 = 2;

fn due(key: &str, tick: u32) -> bool {
    !STREAMED.contains(&key) || tick.is_multiple_of(STREAM_EVERY)
}

/// Merkt sich beim Host, welchen Stand jedes Zustands der Gast zuletzt bekam.
#[derive(Default)]
pub struct StateSender {
    tick: u32,
    sent: BTreeMap<&'static str, (Tick, Vec<u8>)>,
    research_sent: Option<Vec<u8>>,
}

impl StateSender {
    /// Voller Stand; spätere `changes` beziehen sich darauf.
    pub fn snapshot(&mut self, world: &World) -> Vec<StateBlob> {
        self.sent.clear();
        let mut blobs: Vec<_> = world
            .resource::<Replication>()
            .0
            .iter()
            .map(|state| {
                let data = (state.encode)(world);
                self.sent
                    .insert(state.key, ((state.changed_at)(world), data.clone()));
                StateBlob {
                    key: state.key.into(),
                    data,
                }
            })
            .collect();
        let research = crate::economy::research::replica_blob(world);
        self.research_sent = research.as_ref().map(|b| b.data.clone());
        if let Some(b) = research {
            blobs.push(b);
        }
        blobs
    }

    /// Alles, was sich seit der letzten Sendung geändert hat und fällig ist.
    /// Einmal pro Tick aufrufen.
    pub fn changes(&mut self, world: &World) -> Vec<StateBlob> {
        self.changes_with_pose_refresh(world, false)
    }

    /// A volatile frame may have moved confirmed guest poses away from our
    /// last atomic byte baseline. After sending one, reconfirm complete typed
    /// Players/Fleet in the *next atomic* delta even if bytes are unchanged.
    /// Nothing but this explicit follow-up bypasses the normal cadence/dedup.
    pub fn changes_with_pose_refresh(
        &mut self,
        world: &World,
        refresh_poses: bool,
    ) -> Vec<StateBlob> {
        self.tick = self.tick.wrapping_add(1);
        let mut blobs = Vec::new();
        for state in &world.resource::<Replication>().0 {
            let changed_at = (state.changed_at)(world);
            let old = self.sent.get(state.key);
            let force = refresh_poses && matches!(state.key, "spieler" | "flotte");
            if !force
                && (!due(state.key, self.tick) || old.is_some_and(|(at, _)| *at == changed_at))
            {
                continue;
            }
            let data = (state.encode)(world);
            // Mutabler Zugriff ohne echte Änderung kostet keine Bandbreite.
            let differs = old.is_none_or(|(_, sent)| *sent != data);
            self.sent.insert(state.key, (changed_at, data.clone()));
            if force || differs {
                blobs.push(StateBlob {
                    key: state.key.into(),
                    data,
                });
            }
        }
        let research = crate::economy::research::replica_blob(world);
        if let Some(b) = research {
            if self.research_sent.as_ref() != Some(&b.data) {
                self.research_sent = Some(b.data.clone());
                blobs.push(b);
            }
        } else {
            self.research_sent = None;
        }
        blobs
    }
}

pub struct NetSystemsPlugin;

impl Plugin for NetSystemsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Replication>();
    }
}
