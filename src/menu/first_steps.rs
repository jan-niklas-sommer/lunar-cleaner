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
fn collect(local: Res<LocalPlayer>, thaw: Res<TickThaw>, mut steps: ResMut<Steps>) {
    steps.area += thaw
        .0
        .iter()
        .filter(|d| d.cause == Cause::Player(local.0))
        .map(|d| d.direct_m2)
        .sum::<f64>();
    steps.ticks += 1;
    if steps.ticks >= 30 {
        steps.rate = steps.area;
        steps.area = 0.;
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
    let breath = values.werkzeuge["atem"].m2_pro_s.unwrap_or_default();
    let fire = &values.werkzeuge["feuerstock"];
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
        format!(
            "{} für beide frei · {:.1}× nominelle Atem-Leistung · tatsächlich neu: {:.3} m²/s. Im Shop ausrüsten oder 2 drücken.",
            catalog::display_name("feuerstock"),
            fire.m2_pro_s.unwrap_or_default() / breath.max(1e-9),
            steps.rate
        )
    } else if ledger.money >= fire.preis {
        format!(
            "Erster Kauf bereit: {}. B → Shop öffnen.",
            catalog::display_name("feuerstock")
        )
    } else if me.using_tool && steps.rate <= 0. && steps.area <= 0. {
        "Kein neues Eis getroffen. Zielen und zur nächsten unberührten Fläche bewegen – freier Boden bringt kein Geld.".into()
    } else {
        format!(
            "Auf Eis zielen und linke Maustaste halten. Noch {:.3} m² neues Eis bis zum ersten Kauf; tatsächlich neu: {:.3} m²/s.",
            crate::menu::shop::missing_area(
                fire.preis,
                ledger.money,
                values.wirtschaft.geld_pro_m2
            )
            .unwrap_or_default(),
            steps.rate
        )
    };
    lines.set("erste_schritte", text);
}
