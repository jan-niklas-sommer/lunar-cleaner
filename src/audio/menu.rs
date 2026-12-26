//! Kurze, lokale Widgetklänge; ein logischer Fokuswechsel je Frame.
use super::{
    events::{AudioEvent, AudioEvents, AudioSet, UiSound},
    mixer::{AudioRequests, Bus},
};
use crate::menu::widgets::{UiSignal, UiSignals};
use bevy::prelude::*;
#[derive(Resource, Default)]
struct FocusClock(Option<f64>);
fn collect(
    time: Res<Time<Real>>,
    widget: Option<ResMut<UiSignals>>,
    mut raw: ResMut<AudioEvents>,
    mut requests: ResMut<AudioRequests>,
    mut last: ResMut<FocusClock>,
) {
    let mut list = Vec::new();
    if let Some(mut widget) = widget {
        for event in widget.0.drain(..) {
            list.push(match event {
                UiSignal::Focus => UiSound::Focus,
                UiSignal::Activate => UiSound::Activate,
                UiSignal::Back => UiSound::Back,
                UiSignal::Reject => UiSound::Reject,
                UiSignal::Purchase => UiSound::Purchase,
                UiSignal::ConnectionError => UiSound::ConnectionError,
            });
        }
    }
    raw.0.retain(|e| {
        if let AudioEvent::Ui(s) = *e {
            list.push(s);
            false
        } else {
            true
        }
    });
    let mut done = Vec::new();
    for cue in list {
        if done.contains(&cue) {
            continue;
        }
        done.push(cue);
        let now = time.elapsed_secs_f64();
        let (name, gain) = match cue {
            UiSound::Focus => {
                if last.0.is_some_and(|t| now - t < 0.045) {
                    continue;
                }
                last.0 = Some(now);
                ("focus", 0.48)
            }
            UiSound::Activate => ("activate", 0.66),
            UiSound::Back => ("back", 0.56),
            UiSound::Reject => ("reject", 0.78),
            UiSound::Purchase => ("purchase", 0.82),
            UiSound::ConnectionError => ("connection_error", 0.85),
        };
        requests.one_shot(format!("audio/menu/{name}.wav"), Bus::Ui, None, gain, 1.);
    }
}
pub struct MenuAudioPlugin;
impl Plugin for MenuAudioPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FocusClock>()
            .add_systems(Update, collect.in_set(AudioSet::Collect));
    }
}
