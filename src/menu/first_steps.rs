//! Zustandsabhängige Hinweise ohne Tutorialfenster; ausschließlich lokale Anzeige.
use crate::{
    balancing::{Balancing, catalog},
    economy::ledger::Ledger,
    input::HudLines,
    planet::ice::IceWorld,
    preferences::Preferences,
    session::{GameState, LocalPlayer, Players, RoundSetup, SimSet, TickThaw, types::*},
    shop::Inventory,
};
use bevy::prelude::*;
#[derive(Resource, Default)]
struct Steps {
    area: f64,
    ticks: u32,
    rate: f64,
    volume_mode: bool,
    last_removed_m3: Option<f64>,
    epoch: Option<u64>,
    skip: bool,
    first_notice: f32,
    seen_first: bool,
}
pub struct FirstStepsPlugin;
impl Plugin for FirstStepsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Steps>()
            .add_systems(RoundSetup, reset)
            .add_systems(OnEnter(GameState::Playing), baseline)
            .add_systems(OnExit(GameState::Playing), reset)
            .add_systems(FixedUpdate, collect.in_set(SimSet::Output))
            .add_systems(Update, hint.run_if(in_state(GameState::Playing)));
    }
}
fn reset(mut steps: ResMut<Steps>, mut lines: ResMut<HudLines>) {
    *steps = default();
    lines.clear("erste_schritte");
}
fn baseline(mut steps: ResMut<Steps>, stock: Res<Inventory>, ice: Res<IceWorld>) {
    steps.skip = stock.tools.len() > 1 || ice.completed_count() > 0;
}
fn collect(
    local: Res<LocalPlayer>,
    thaw: Res<TickThaw>,
    ice: Res<IceWorld>,
    epoch: Option<Res<crate::session::SnapshotEpoch>>,
    mut steps: ResMut<Steps>,
) {
    let volume = ice.volume();
    let new_epoch = epoch.as_ref().map(|e| e.0);
    if steps.epoch != new_epoch || steps.volume_mode != volume.is_some() {
        steps.epoch = new_epoch;
        steps.volume_mode = volume.is_some();
        steps.last_removed_m3 = volume.map(|v| v.removed_m3());
        steps.area = 0.0;
        steps.rate = 0.0;
        steps.ticks = 0;
        return;
    }
    if let Some(v) = volume {
        // Guest absolute updates may coalesce receipts. Use actual confirmed
        // team volume delta, never speculate per-player grant or legacy m².
        let removed = v.removed_m3();
        steps.area += (removed - steps.last_removed_m3.unwrap_or(removed)).max(0.0);
        steps.last_removed_m3 = Some(removed);
    } else {
        steps.area += thaw
            .0
            .iter()
            .filter(|d| d.cause == Cause::Player(local.0))
            .map(|d| d.direct_m2)
            .sum::<f64>();
    }
    steps.ticks += 1;
    if steps.ticks >= crate::session::TICK_HZ as u32 {
        steps.rate = steps.area / (f64::from(steps.ticks) / crate::session::TICK_HZ);
        steps.area = 0.0;
        steps.ticks = 0;
    }
}

fn hint(
    time: Res<Time>,
    prefs: Res<Preferences>,
    stock: Res<Inventory>,
    values: Res<Balancing>,
    ledger: Res<Ledger>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    mut steps: ResMut<Steps>,
    mut lines: ResMut<HudLines>,
    base: Option<Res<crate::game::home_base::HomeBase>>,
    ice: Res<IceWorld>,
    scan: Option<Res<crate::ui::hud::ScannerFrame>>,
    epoch: Option<Res<crate::session::SnapshotEpoch>>,
) {
    if steps.skip || !prefs.hints || stock.tools.len() > 2 {
        lines.clear("erste_schritte");
        return;
    }
    let Some(me) = players.get(local.0).filter(|p| p.connected) else {
        lines.clear("erste_schritte");
        return;
    };
    if me.vehicle.is_some()
        || (stock.tools.len() == 1
            && base
                .as_ref()
                .is_some_and(|b| crate::game::home_intro::in_station(b, me.pose.pos)))
    {
        lines.clear("erste_schritte");
        return;
    }
    let lang = prefs.language;
    use crate::ui::locale::{self, localized};
    let fire = &values.werkzeuge["feuerstock"];
    let volume = ice.volume();
    let current = scan
        .as_ref()
        .and_then(|s| s.reading(epoch.as_ref().map_or(0, |e| e.0), &me.tool));
    let rate = if volume.is_some() {
        localized!(
            lang,
            "Team-Abtrag: {}/s",
            "Team removal: {}/s",
            locale::numeric_de(lang, crate::ui::hud::volume_amount(steps.rate))
        )
    } else {
        localized!(
            lang,
            "tatsächlich neu: {} m²/s",
            "Newly thawed: {} m²/s",
            locale::decimal(lang, steps.rate, 3)
        )
    };
    let text = if stock.tools.contains("feuerstock") {
        if !steps.seen_first {
            steps.seen_first = true;
            steps.first_notice = time.elapsed_secs();
        }
        if me.tool == "feuerstock" && time.elapsed_secs() - steps.first_notice > 6. {
            steps.skip = true;
            lines.clear("erste_schritte");
            return;
        }
        if me.tool == "feuerstock" {
            // Confirmed selected equipment, not another prompt to equip it.
            if volume.is_some() {
                localized!(
                    lang,
                    "Wirkung hängt vom Eis ab. {}.",
                    "Effect depends on the ice. {}.",
                    rate
                )
            } else {
                rate
            }
        } else {
            localized!(
                lang,
                "{} für beide frei. Im Shop ausrüsten oder 2 drücken.",
                "{} unlocked for both. Equip in shop or press 2.",
                locale::equipment(lang, "feuerstock")
            )
        }
    } else if ledger.affordability(fire.preis).is_ok() {
        // The actual upper-left next-tool offer already shows its exact price,
        // availability and shop shortcut. Repeating that in the radio is not
        // extra guidance; make space for the actual world and nearby actions.
        lines.clear("erste_schritte");
        return;
    } else if !ledger.money.is_finite()
        || ledger.money < 0.
        || !fire.preis.is_finite()
        || fire.preis < 0.
    {
        lines.clear("erste_schritte");
        return;
    } else if volume.is_some() {
        let missing = (fire.preis - ledger.money).max(0.);
        if let Some(read) = current {
            if read.material.is_none() {
                lang.text(
                    "Freier Boden bringt kein Geld. Eis suchen.",
                    "Clear ground earns no money. Find ice.",
                )
                .into()
            } else if let (Some(mat), Some(eff), Some(tariff)) =
                (read.material, read.efficiency, read.tariff)
            {
                if eff == 0. {
                    localized!(
                        lang,
                        "{}: keine Wirkung. Weicheres Eis suchen.",
                        "{}: no effect. Find softer ice.",
                        locale::material(lang, mat)
                    )
                } else if tariff.is_finite() && tariff > 0. {
                    // The scanner already names this actual material, its
                    // effectiveness and tariff. Keep just the conditional
                    // remaining work (no guarantee if target changes).
                    localized!(
                        lang,
                        "Erster Kauf: ca. {} bei diesem Eis.\n{}.",
                        "First purchase: about {} on this ice.\n{}.",
                        locale::numeric_de(lang, crate::ui::hud::volume_amount(missing / tariff)),
                        rate
                    )
                } else {
                    lang.text(
                        "Auf Eis zielen und linke Maustaste halten.",
                        "Aim at ice and hold left mouse.",
                    )
                    .into()
                }
            } else {
                lang.text(
                    "Auf Eis zielen und linke Maustaste halten.",
                    "Aim at ice and hold left mouse.",
                )
                .into()
            }
        } else if me.using_tool && steps.rate <= 0. && steps.area <= 0. {
            lang.text(
                "Kein neues Eis getroffen. Ziel wechseln.",
                "No fresh ice hit. Change target.",
            )
            .into()
        } else {
            lang.text(
                "Auf Eis zielen und linke Maustaste halten.",
                "Aim at ice and hold left mouse.",
            )
            .into()
        }
    } else if me.using_tool && steps.rate <= 0. && steps.area <= 0. {
        lang.text(
            "Kein neues Eis getroffen. Unberührtes Eis suchen.",
            "No fresh ice hit. Find untouched ice.",
        )
        .into()
    } else if steps.rate > 0. || steps.area > 0. {
        localized!(
            lang,
            "Erster Kauf: noch {} m².\n{}.",
            "First purchase: {} m² more.\n{}.",
            locale::decimal(
                lang,
                crate::menu::shop::missing_area(
                    fire.preis,
                    ledger.money,
                    values.wirtschaft.geld_pro_m2
                )
                .unwrap_or_default(),
                3
            ),
            rate
        )
    } else {
        lang.text(
            "Auf Eis zielen und linke Maustaste halten.",
            "Aim at ice and hold left mouse.",
        )
        .into()
    };
    lines.set("erste_schritte", text);
}
