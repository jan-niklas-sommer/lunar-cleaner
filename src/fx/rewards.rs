//! Weltliches Abschlussfeedback, unabhängig von Konto und HUD.
//! Das bestehende HUD zeigt allein die bestätigten Summen und den nächsten
//! Bonus. Hier entsteht nur eine kurze visuelle Feldkanten-Welle.
use crate::{
    planet::{grid::PlanetGrid, ice::IceWorld},
    preferences::Preferences,
    session::{GameState, SimSet, SnapshotEpoch, TickThaw, types::HexId},
    world_origin::WorldOrigin,
};
use bevy::{math::DVec3, prelude::*};
use std::collections::{BTreeMap, BTreeSet};

const MAX_PULSES: usize = 12;
#[derive(Resource, Default)]
struct Pulses {
    epoch: Option<u64>,
    active: BTreeMap<HexId, (f32, bool)>,
}

pub struct RewardFxPlugin;
impl Plugin for RewardFxPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Pulses>()
            .add_systems(
                FixedUpdate,
                collect
                    .in_set(SimSet::Output)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(Update, draw.run_if(in_state(GameState::Playing)));
    }
}

fn collect(
    epoch: Res<SnapshotEpoch>,
    thaw: Res<TickThaw>,
    ice: Res<IceWorld>,
    mut pulses: ResMut<Pulses>,
) {
    if pulses.epoch != Some(epoch.0) {
        pulses.epoch = Some(epoch.0);
        pulses.active.clear();
        return;
    }
    let fields: BTreeSet<_> = thaw
        .0
        .iter()
        .filter(|d| d.completed && ice.is_complete(d.hex))
        .map(|d| d.hex)
        .collect();
    for h in fields.into_iter().take(MAX_PULSES) {
        if pulses.active.len() >= MAX_PULSES && !pulses.active.contains_key(&h) {
            break;
        }
        pulses.active.entry(h).or_insert((0.0, ice.all_complete()));
    }
}

fn draw(
    time: Res<Time>,
    grid: Res<PlanetGrid>,
    origin: Res<WorldOrigin>,
    prefs: Option<Res<Preferences>>,
    mut pulses: ResMut<Pulses>,
    mut gizmos: Gizmos,
) {
    let reduced = prefs.as_ref().is_some_and(|p| p.reduced_motion);
    let dt = time.delta_secs().min(0.1);
    pulses.active.retain(|_, (age, won)| {
        *age += dt;
        *age < if *won { 2.4 } else { 1.15 }
    });
    for (&hex, &(age, won)) in &pulses.active {
        if hex.0 as usize >= grid.len() {
            continue;
        }
        let life = if won { 2.4 } else { 1.15 };
        let t = age / life;
        let corners = grid.corners(hex);
        let center = grid.center(hex);
        let lift = if reduced {
            0.12
        } else {
            0.12 + 0.55 * f64::from(t)
        };
        let color = if won {
            Color::srgba(0.99, 0.88, 0.48, (1.0 - t) * 0.95)
        } else {
            Color::srgba(0.33, 1.0, 0.78, (1.0 - t) * 0.85)
        };
        let point = |dir: DVec3| (dir * (grid.radius() + lift) - origin.0).as_vec3();
        // Genau dieselbe Feldkante; kurzer heller Ring, nicht eine neue Eisschale.
        for (i, &a) in corners.iter().enumerate() {
            let b = corners[(i + 1) % corners.len()];
            let steps = if reduced { 3 } else { 12 };
            let mut segment = Vec::with_capacity(steps + 1);
            for j in 0..=steps {
                let edge = a.lerp(b, j as f64 / steps as f64).normalize();
                // Ausgedehnter Impuls bleibt innerhalb des fertigen Feldes.
                let dir = if reduced {
                    edge
                } else {
                    edge.lerp(center, 0.02 * (1.0 - f64::from(t))).normalize()
                };
                segment.push(point(dir));
            }
            gizmos.linestrip(segment, color);
        }
    }
}
