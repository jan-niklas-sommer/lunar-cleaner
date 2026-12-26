//! Kurze lokale Konsolenklaenge. Ein sichtbarer/logischer Fokuswechsel
//! erzeugt hoechstens einen Impuls; Bestaetigung/Quittung ersetzt Fokus.
use super::{
    events::{AudioEvent, AudioEvents, AudioSet, UiSound},
    mixer::{AudioRequests, Bus},
};
use crate::menu::widgets::{UiSignal, UiSignals};
use bevy::prelude::*;

const FOCUS_MIN_GAP_S: f64 = 0.062;

#[derive(Resource, Default)]
struct MenuCueState {
    last_focus: Option<f64>,
    probe: bool,
}
impl MenuCueState {
    fn select(&mut self, now: f64, list: &[UiSound]) -> Option<UiSound> {
        // Ein physisches Einrasten kann Fokus UND Activate melden; ein
        // synchroner Fehler bzw. Kaufbeleg soll nicht durch Klicks verdeckt werden.
        // Ein spaeter eintreffender Beleg bleibt ein eigenstaendiger Impuls.
        for cue in [
            UiSound::ConnectionError,
            UiSound::Reject,
            UiSound::Purchase,
            UiSound::Back,
            UiSound::Activate,
        ] {
            if list.contains(&cue) {
                // Kein zweiter Fokusimpuls unmittelbar hinter derselben Aktion.
                self.last_focus = Some(now);
                return Some(cue);
            }
        }
        if list.contains(&UiSound::Focus)
            && !self
                .last_focus
                .is_some_and(|t| now >= t && now - t < FOCUS_MIN_GAP_S)
        {
            self.last_focus = Some(now);
            return Some(UiSound::Focus);
        }
        None
    }
}
fn collect(
    time: Res<Time<Real>>,
    widget: Option<ResMut<UiSignals>>,
    mut raw: ResMut<AudioEvents>,
    mut requests: ResMut<AudioRequests>,
    mut state: ResMut<MenuCueState>,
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
    let now = time.elapsed_secs_f64();
    let Some(cue) = state.select(now, &list) else {
        return;
    };
    let (name, gain) = match cue {
        UiSound::Focus => ("focus", 0.44),
        UiSound::Activate => ("activate", 0.68),
        UiSound::Back => ("back", 0.56),
        UiSound::Reject => ("reject", 0.77),
        UiSound::Purchase => ("purchase", 0.86),
        UiSound::ConnectionError => ("connection_error", 0.78),
    };
    requests.one_shot(format!("audio/menu/{name}.wav"), Bus::Ui, None, gain, 1.);
    // Opt-in Messpunkt am echten Spiel: Dispatch, nicht behauptete Wiedergabe.
    if state.probe {
        info!("menu-audio cue={name} frame-time={now:.3}");
    }
}
pub struct MenuAudioPlugin;
impl Plugin for MenuAudioPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(MenuCueState {
            probe: std::env::var("LUNEX_AUDIO_PROBE").as_deref() == Ok("1"),
            ..default()
        })
        .add_systems(Update, collect.in_set(AudioSet::Collect));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn e79_fokus_entprellung_und_quittung() {
        let mut state = MenuCueState::default();
        assert_eq!(state.select(0., &[]), None);
        assert_eq!(
            state.select(0.01, &[UiSound::Focus, UiSound::Focus]),
            Some(UiSound::Focus)
        );
        assert_eq!(state.select(0.02, &[UiSound::Focus]), None);
        assert_eq!(state.select(0.07, &[UiSound::Focus]), None);
        assert_eq!(state.select(0.08, &[UiSound::Focus]), Some(UiSound::Focus));
        assert_eq!(
            state.select(0.09, &[UiSound::Focus, UiSound::Activate]),
            Some(UiSound::Activate)
        );
        assert_eq!(state.select(0.10, &[UiSound::Focus]), None);
        assert_eq!(
            state.select(0.11, &[UiSound::Purchase]),
            Some(UiSound::Purchase)
        );
        assert_eq!(state.select(0.12, &[]), None);
        assert_eq!(
            state.select(0.13, &[UiSound::Activate, UiSound::Reject]),
            Some(UiSound::Reject)
        );
        assert_eq!(state.select(0.14, &[UiSound::Back]), Some(UiSound::Back));
        assert_eq!(
            state.select(0.15, &[UiSound::ConnectionError, UiSound::Focus]),
            Some(UiSound::ConnectionError)
        );
        // Keine Warteschlange: nach einer Sekunde Ruhe nichts nachspielen.
        assert_eq!(state.select(1.15, &[]), None);
    }

    #[test]
    fn e79_echte_widget_signale_ohne_doppelten_audioauftrag() {
        let mut a = App::new();
        a.init_resource::<Time<Real>>()
            .init_resource::<UiSignals>()
            .init_resource::<AudioEvents>()
            .init_resource::<AudioRequests>()
            .add_plugins(MenuAudioPlugin);
        let tick = |a: &mut App, events: &[UiSignal], ms: u64| {
            a.world_mut()
                .resource_mut::<Time<Real>>()
                .advance_by(Duration::from_millis(ms));
            a.world_mut()
                .resource_mut::<UiSignals>()
                .0
                .extend_from_slice(events);
            a.update();
            assert!(a.world().resource::<UiSignals>().0.is_empty());
            let n = a.world().resource::<AudioRequests>().queued();
            *a.world_mut().resource_mut::<AudioRequests>() = AudioRequests::default();
            n
        };
        assert_eq!(tick(&mut a, &[], 16), 0);
        assert_eq!(tick(&mut a, &[UiSignal::Focus, UiSignal::Focus], 16), 1);
        assert_eq!(tick(&mut a, &[UiSignal::Focus], 16), 0);
        assert_eq!(tick(&mut a, &[], 200), 0);
        assert_eq!(tick(&mut a, &[UiSignal::Focus, UiSignal::Activate], 16), 1);
        a.world_mut()
            .resource_mut::<AudioEvents>()
            .0
            .push(AudioEvent::Ui(UiSound::Purchase));
        assert_eq!(tick(&mut a, &[UiSignal::Purchase, UiSignal::Focus], 16), 1);
        assert_eq!(tick(&mut a, &[], 500), 0);

        // 1 s ununterbrochenes schnelles Navigieren: Obergrenze statt
        // 120 Einzelimpulsen, danach keinerlei Phantom-Fokus.
        let mut count = 0;
        for _ in 0..120 {
            count += tick(&mut a, &[UiSignal::Focus], 8);
        }
        assert!((12..=16).contains(&count), "{count} Fokusimpulse / 0.96s");
        assert_eq!(tick(&mut a, &[], 500), 0);
    }
}
