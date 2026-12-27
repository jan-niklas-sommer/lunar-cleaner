//! E164 native adapter: project the actual E163 archive into the existing
//! Cozy gallery. Art keys and UI status cannot create an award.
use crate::{
    session::{LocalPlayer, SnapshotEpoch, types::PlayerId},
    stats::achievements::{
        AchievementEligibility, AchievementId, AchievementSnapshot, AchievementState,
    },
    ui::achievement_gallery::{
        AchievementEntry, AchievementGallery, AchievementGalleryPlugin, BadgeArt, BadgeProgress,
        BadgeText, BadgeVisual, GalleryEligibility, GallerySnapshot, UnlockNotice,
    },
};
use bevy::prelude::*;

fn text(de: &str, en: &str) -> BadgeText {
    BadgeText::new(de, en)
}
fn reason(e: AchievementEligibility) -> GalleryEligibility {
    use AchievementEligibility::*;
    match e {
        Eligible => GalleryEligibility::Eligible,
        Freeplay => GalleryEligibility::Freeplay,
        Sandbox => GalleryEligibility::Sandbox,
        Developer => GalleryEligibility::Developer,
        NoWorld => GalleryEligibility::Disabled(text(
            "Starte eine bestätigte Kampagne, um Fortschritt zu sammeln.",
            "Start a confirmed campaign to earn progress.",
        )),
        MissingThresholds => GalleryEligibility::Disabled(text(
            "Das bestätigte Erfolgsprofil fehlt.",
            "The confirmed achievement profile is missing.",
        )),
        MissingMode => GalleryEligibility::Disabled(text(
            "Die bestätigte Weltmodus-Herkunft fehlt.",
            "The confirmed world-mode provenance is missing.",
        )),
        LockedOrigin => GalleryEligibility::Disabled(text(
            "Diese Welt ist nicht für neue Kampagnenerfolge berechtigt.",
            "This world is not eligible for new campaign achievements.",
        )),
        MissingBaseline => GalleryEligibility::Disabled(text(
            "Für diese Welt fehlt der bestätigte Erfolgsstand beim Laden.",
            "The confirmed achievement baseline for this world is missing.",
        )),
        UnconfirmedGuest => GalleryEligibility::Disabled(text(
            "Warte auf den vom Host bestätigten Erfolgsstand.",
            "Waiting for the host's confirmed achievement state.",
        )),
    }
}
fn badge_info(id: AchievementId) -> (BadgeArt, BadgeText, BadgeText) {
    use AchievementId::*;
    match id {
        Mundgeruch => (
            BadgeArt::Mundgeruch,
            text("Mundgeruch", "Bad Breath"),
            text(
                "Eigener, bestätigter direkter Atemabtrag. Automatische Restschmelze zählt nicht.",
                "Your own confirmed direct breath clearing. Automatic remainder clearing does not count.",
            ),
        ),
        LeichtUebertrieben => (
            BadgeArt::LeichtUebertrieben,
            text("Leicht übertrieben", "Slight Overkill"),
            text(
                "Gesperrt bis letzter direkter Treffer und tatsächliche verbleibende Referenzeisfläche sicher bestätigt sind.",
                "Locked until the final direct action and actual remaining reference ice area can be confirmed.",
            ),
        ),
        Breath => (
            BadgeArt::Breath,
            text("Atem", "Breath"),
            text(
                "Entferne erstmals selbst eine tatsächlich bestätigte direkte Eismenge mit Atem. Kein Automatikrest.",
                "Remove your first confirmed direct ice with breath. Automatic remainder does not count.",
            ),
        ),
        FirstVein => (
            BadgeArt::FirstVein,
            text("Erste Ader", "First Vein"),
            text(
                "Entferne selbst erstmals bestätigtes Kristalleis direkt.",
                "Personally remove your first confirmed crystal ice directly.",
            ),
        ),
        Coop => (
            BadgeArt::Coop,
            text("Zusammen auftauen", "Better Together"),
            text(
                "Host und Gast tragen in derselben bestätigten Quittung jeweils direkt Eis ab. Beide verdienen das Abzeichen.",
                "Host and guest each directly clear ice in the same confirmed receipt. Both earn the badge.",
            ),
        ),
        Fleet => (
            BadgeArt::Fleet,
            text("Flotte", "Fleet"),
            text(
                "Vergrößere die gemeinsame Flotte mit einem bestätigten Kauf auf mindestens drei eigene Fahrzeuge.",
                "Expand the shared fleet to at least three owned vehicles with a confirmed purchase.",
            ),
        ),
        Research => (
            BadgeArt::Research,
            text("Forschung", "Research"),
            text(
                "Schließe im Team einen tatsächlich bezahlten Forschungsfortschritt ab.",
                "Complete a genuinely paid team research upgrade.",
            ),
        ),
        Orbit => (
            BadgeArt::Orbit,
            text("Orbit", "Orbit"),
            text(
                "Gesperrt bis bestätigte Orbitalreise-Ereignisse verfügbar sind.",
                "Locked until confirmed orbital travel events are available.",
            ),
        ),
        Prestige => (
            BadgeArt::Prestige,
            text("Prestige", "Prestige"),
            text(
                "Gesperrt bis ein vollständig bestätigter offizieller Prestige-Übergang verfügbar ist.",
                "Locked until a fully confirmed official prestige transition is available.",
            ),
        ),
    }
}
/// Stable actual source projection. Unsupported data does not become zero
/// progress or a speculative target; the corresponding entry is locked.
pub fn entries(
    snapshot: Option<&AchievementSnapshot>,
    player: Option<PlayerId>,
    status: AchievementEligibility,
) -> Vec<AchievementEntry> {
    AchievementId::ALL.into_iter().map(|id|{
        let (artwork,title,mut criterion)=badge_info(id);let earned=snapshot.zip(player).is_some_and(|(s,p)|s.earned(p,id));
        let mut progress=None;
        if id==AchievementId::Mundgeruch{
            if let Some((s,p))=snapshot.zip(player){
                let target=s.thresholds().mundgeruch_direct_m3;
                criterion=BadgeText::new(format!("{target:.0} m³ eigener, bestätigter direkter Atemabtrag. Automatische Restschmelze zählt nicht."),format!("{target:.0} m³ of your own confirmed direct breath clearing. Automatic remainder clearing does not count."));
                if status==AchievementEligibility::Eligible{
                    if let Some(current)=s.breath_m3(p){progress=Some(BadgeProgress{current,target,exact_caption:BadgeText::new(format!("{current:.3} / {target:.3} m³"),format!("{current:.3} / {target:.3} m³"))});}
                }
            }
        }
        let state=if earned{BadgeVisual::Earned}else if progress.as_ref().is_some_and(|p|p.current>0.){BadgeVisual::InProgress}else{BadgeVisual::Locked};
        AchievementEntry{id:id.key().into(),artwork,title,criterion,state,progress}
    }).collect()
}
#[derive(Resource, Default)]
struct Bridge {
    scope: Option<(Option<[u8; 16]>, u64, Option<PlayerId>)>,
    revision: u64,
}
fn sync_gallery(
    state: Res<AchievementState>,
    epoch: Option<Res<SnapshotEpoch>>,
    local: Option<Res<LocalPlayer>>,
    mut bridge: ResMut<Bridge>,
    mut gallery: ResMut<AchievementGallery>,
) {
    let player = local
        .as_deref()
        .map(|p| p.0)
        .filter(|p| matches!(*p, PlayerId::HOST | PlayerId::GUEST));
    let epoch = state
        .epoch()
        .or_else(|| epoch.as_deref().map(|e| e.0))
        .unwrap_or(0);
    let scope = (state.world(), epoch, player);
    let mut baseline = bridge.scope != Some(scope) || gallery.snapshot().is_none();
    let status = if player.is_none() && state.status() == AchievementEligibility::Eligible {
        AchievementEligibility::MissingBaseline
    } else {
        state.status()
    };
    let mut next = GallerySnapshot {
        epoch,
        revision: bridge.revision,
        unlock_floor: state
            .snapshot()
            .map_or(0, AchievementSnapshot::unlock_floor),
        eligibility: reason(status),
        entries: entries(state.snapshot(), player, status),
    };
    baseline |= gallery
        .snapshot()
        .is_some_and(|s| next.unlock_floor < s.unlock_floor);
    if !baseline && gallery.snapshot() == Some(&next) {
        return;
    }
    if baseline {
        gallery.clear();
        bridge.scope = Some(scope);
        bridge.revision = bridge.revision.saturating_add(1);
        next.revision = bridge.revision;
        if let Err(e) = gallery.install_snapshot(next) {
            debug!("{e}");
        }
        return;
    }
    let old_floor = gallery.snapshot().map_or(0, |s| s.unlock_floor);
    bridge.revision = bridge.revision.saturating_add(1);
    next.revision = bridge.revision;
    // Live receipts only, never derive celebration from a new earned row or
    // restored receipt floor. Another player's award stays private to them.
    let notices = state
        .live_awards()
        .iter()
        .filter(|r| Some(r.player) == player && r.serial > old_floor)
        .map(|r| UnlockNotice {
            epoch,
            serial: r.serial,
            id: r.id.key().into(),
        })
        .collect::<Vec<_>>();
    if let Err(e) = gallery.apply_live(next, &notices) {
        debug!("{e}");
    }
}
pub struct AchievementRuntimePlugin;
impl Plugin for AchievementRuntimePlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<AchievementGalleryPlugin>() {
            app.add_plugins(AchievementGalleryPlugin);
        }
        app.init_resource::<Bridge>()
            .add_systems(Update, sync_gallery);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e164_runtime_missing_source_never_generates_progress_or_award() {
        let rows = entries(None, Some(PlayerId::HOST), AchievementEligibility::Eligible);
        assert_eq!(rows.len(), 9);
        assert_eq!(
            rows.iter()
                .map(|r| &r.id)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            9
        );
        assert_eq!(
            rows.iter()
                .map(|r| r.artwork)
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            9
        );
        assert!(
            rows.iter()
                .all(|r| r.state == BadgeVisual::Locked && r.progress.is_none())
        );
        assert_eq!(
            rows.iter()
                .filter(|r| r.artwork == BadgeArt::Mundgeruch)
                .count(),
            1
        );
        assert_eq!(
            rows.iter()
                .filter(|r| r.artwork == BadgeArt::LeichtUebertrieben)
                .count(),
            1
        );
        assert!(!reason(AchievementEligibility::MissingBaseline).eligible());
        assert!(!reason(AchievementEligibility::UnconfirmedGuest).eligible());
        assert!(!reason(AchievementEligibility::MissingThresholds).eligible());
    }
}
