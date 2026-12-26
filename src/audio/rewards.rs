//! Genau ein lokaler Klang je bestätigter Abschlussgruppe, nie aus einem
//! Snapshot. Der Kontostand wird nur gelesen, nicht verändert.
use super::mixer::{AudioRequests, Bus};
use crate::{
    economy::ledger::Ledger,
    session::{GameState, RoundSetup, SimSet, SnapshotEpoch, TickThaw},
    victory::Victory,
};
use bevy::prelude::*;
use std::collections::BTreeSet;

#[derive(Resource, Default)]
struct RewardCursor {
    epoch: Option<u64>,
    completed: u32,
    won: bool,
}
fn confirmed(
    thaw: Res<TickThaw>,
    ledger: Res<Ledger>,
    victory: Res<Victory>,
    epoch: Option<Res<SnapshotEpoch>>,
    mut cursor: ResMut<RewardCursor>,
    mut req: ResMut<AudioRequests>,
) {
    let seed = epoch.as_ref().map_or(0, |e| e.0);
    if cursor.epoch != Some(seed) {
        cursor.epoch = Some(seed);
        cursor.completed = ledger.completed;
        cursor.won = victory.won;
        return;
    }
    let ids: BTreeSet<_> = thaw
        .0
        .iter()
        .filter(|d| d.completed)
        .map(|d| d.hex)
        .collect();
    if !ids.is_empty() && ledger.completed > cursor.completed {
        let file = if victory.won && !cursor.won {
            "victory"
        } else if ids.len() > 1 {
            "multiple"
        } else {
            "field"
        };
        // Der gemeinsame Gewinn ist bereits sichtbar im HUD; keine Auszahlung
        // und keine gestapelten Einzeltöne hier.
        req.one_shot(
            format!("audio/rewards/{file}.wav"),
            Bus::Ambience,
            None,
            0.9,
            1.,
        );
    }
    cursor.completed = ledger.completed;
    cursor.won = victory.won;
}
pub struct RewardAudioPlugin;
impl Plugin for RewardAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<RewardCursor>()
            .add_systems(
                RoundSetup,
                |mut c: ResMut<RewardCursor>, epoch: Option<Res<SnapshotEpoch>>| {
                    *c = default();
                    c.epoch = Some(epoch.as_ref().map_or(0, |e| e.0));
                },
            )
            .add_systems(
                FixedUpdate,
                confirmed
                    .in_set(SimSet::Output)
                    .run_if(in_state(GameState::Playing)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::types::{Cause, HexId, ThawDelta};
    #[test]
    fn bestaetigte_gruppe_ein_klang_kein_snapshot_klang() {
        let mut app = App::new();
        app.init_resource::<TickThaw>()
            .init_resource::<Ledger>()
            .init_resource::<Victory>()
            .init_resource::<RewardCursor>()
            .init_resource::<SnapshotEpoch>()
            .init_resource::<AudioRequests>()
            .add_systems(Update, confirmed);
        app.update(); // Ausgangsstand
        let hit = |hex| ThawDelta {
            hex: HexId(hex),
            cause: Cause::Dev,
            direct_m2: 2.,
            auto_m2: 1.,
            completed: true,
            hex_thawed_m2: 100.,
        };
        app.world_mut().resource_mut::<TickThaw>().0 = vec![hit(0), hit(1)];
        app.world_mut().resource_mut::<Ledger>().completed = 2;
        app.update();
        assert_eq!(app.world().resource::<AudioRequests>().queued(), 1);
        app.update(); // dieselbe Bestätigung darf nicht noch einmal klingen
        assert_eq!(app.world().resource::<AudioRequests>().queued(), 1);
        app.world_mut().resource_mut::<SnapshotEpoch>().0 += 1;
        app.world_mut().resource_mut::<Ledger>().completed = 5;
        app.update(); // geladener/replizierter Altstand ist kein neuer Gewinn
        assert_eq!(app.world().resource::<AudioRequests>().queued(), 1);
    }
}
