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
    let Some(me) = players.get(local.0) else {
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
    let breath = values.werkzeuge["atem"].m2_pro_s.unwrap_or_default();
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
            locale::decimal(lang,steps.rate,3)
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
        if volume.is_some() {
            localized!(
                lang,
                "{} für beide frei · {}. Im Shop ausrüsten oder 2 drücken; Wirkung hängt vom Material ab.",
                "{} unlocked for both · {}. Equip in shop or press 2; effect depends on material.",
                locale::equipment(lang, "feuerstock"),
                rate
            )
        } else {
            localized!(
                lang,
                "{} für beide frei · {}× nominelle Atem-Leistung · {}. Im Shop ausrüsten oder 2 drücken.",
                "{} unlocked for both · {}× nominal Breath output · {}. Equip in shop or press 2.",
                locale::equipment(lang, "feuerstock"),
                locale::decimal(lang,fire.m2_pro_s.unwrap_or_default() / breath.max(1e-9),1),
                rate
            )
        }
    } else if ledger.money >= fire.preis {
        localized!(
            lang,
            "Erster Kauf bereit: {}. B → Shop öffnen.",
            "First purchase ready: {}. B → Open shop.",
            locale::equipment(lang, "feuerstock")
        )
    } else if volume.is_some() {
        let missing = (fire.preis - ledger.money).max(0.0);
        let mut detail = localized!(
            lang,
            "Noch {} Geld bis zum ersten Kauf; {}.",
            "{} more money until first purchase; {}.",
            locale::numeric_de(lang, crate::economy::ledger::format_money(missing)),
            rate
        );
        if let Some(read) = current {
            if let (Some(mat), Some(eff), Some(tariff)) =
                (read.material, read.efficiency, read.tariff)
            {
                if eff == 0.0 {
                    detail.push_str(&localized!(
                        lang,
                        " {}: unwirksam. Weicheres Eis suchen.",
                        " {}: no effect. Find softer ice.",
                        locale::material(lang, mat)
                    ));
                } else if tariff.is_finite() && tariff > 0.0 {
                    // Conditional conversion at the actual frozen target
                    // tariff; different material or depth changes the result.
                    detail.push_str(&localized!(
                        lang,
                        " Bei {} ({:.0}% Wirkung): etwa {} neu abbauen.",
                        " On {} ({:.0}% effect): remove about {} more.",
                        locale::material(lang, mat),
                        eff * 100.0,
                        locale::numeric_de(lang, crate::ui::hud::volume_amount(missing / tariff))
                    ));
                }
            } else if read.material.is_none() {
                detail.push_str(lang.text(
                    " Freier Boden bringt kein Geld.",
                    " Clear ground earns no money.",
                ));
            }
        } else {
            detail.push_str(lang.text(
                " Auf Eis zielen und linke Maustaste halten.",
                " Aim at ice and hold left mouse.",
            ));
        }
        detail
    } else if me.using_tool && steps.rate <= 0. && steps.area <= 0. {
        lang.text("Kein neues Eis getroffen. Zielen und zur nächsten unberührten Fläche bewegen – freier Boden bringt kein Geld.","No fresh ice hit. Move to the next untouched area – clear ground earns no money.").into()
    } else {
        localized!(
            lang,
            "Auf Eis zielen und linke Maustaste halten. Noch {} m² neues Eis bis zum ersten Kauf; tatsächlich neu: {} m²/s.",
            "Aim at ice and hold left mouse. {} m² fresh ice to first purchase; newly thawed: {} m²/s.",
            locale::decimal(lang,crate::menu::shop::missing_area(
                fire.preis,
                ledger.money,
                values.wirtschaft.geld_pro_m2
            ).unwrap_or_default(),3),
            locale::decimal(lang,steps.rate,3)
        )
    };
    lines.set("erste_schritte", text);
}
