use bevy::prelude::*;
use bevy::{picking::hover::Hovered, ui::Pressed, ui_widgets::Button as NativeButton};

use crate::Player;
use crate::preview_economy::{ForestEconomy, ForestTool};

/// Input must run before the first-person movement and warming systems.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PreviewShopSet {
    Input,
    Ui,
}

pub struct PreviewShopPlugin;

impl Plugin for PreviewShopPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ShopState>()
            .configure_sets(Update, (PreviewShopSet::Input, PreviewShopSet::Ui).chain())
            .add_systems(Startup, setup)
            .add_systems(Update, input.in_set(PreviewShopSet::Input))
            .add_systems(Update, refresh.in_set(PreviewShopSet::Ui));
    }
}

#[derive(Resource, Default)]
pub struct ShopState {
    pub open: bool,
    focus: usize,
    status: String,
    pending: Option<usize>,
}

impl ShopState {
    /// Queue the same validated action used by keyboard and mouse for native proof.
    pub fn request_purchase(&mut self, index: usize) {
        self.pending = Some(index);
    }
}

#[derive(Component)]
struct Overlay;

#[derive(Component)]
struct ShopRow(usize);

#[derive(Component)]
struct CloseButton;

#[derive(Component)]
enum Label {
    Wallet,
    Tool,
    Hint,
    ShopBalance,
    Status,
    RowName(usize),
    RowStats(usize),
    RowAction(usize),
}

const PAPER: Color = Color::srgb(0.99, 0.93, 0.77);
const INK: Color = Color::srgb(0.10, 0.24, 0.23);
const TEAL: Color = Color::srgb(0.12, 0.31, 0.30);
const GOLD: Color = Color::srgb(0.55, 0.30, 0.12);
const MUTED: Color = Color::srgb(0.36, 0.40, 0.37);
const BASE: Vec2 = Vec2::new(-20., 18.);
const SHOP_RADIUS: f32 = 12.;

fn base_distance(players: &Query<&Transform, With<Player>>) -> Option<f32> {
    players
        .iter()
        .next()
        .map(|t| Vec2::new(t.translation.x, t.translation.z).distance(BASE))
}

fn currency(value: f64) -> String {
    format!("{value:.2}").replace('.', ",")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Unavailable,
    Equipped,
    Equip,
    Free,
    Buy,
    CannotAfford,
}

fn row_action(
    supported: bool,
    selected: bool,
    owned: bool,
    sandbox: bool,
    price: f64,
    balance: f64,
) -> Action {
    if !supported {
        Action::Unavailable
    } else if selected {
        Action::Equipped
    } else if owned {
        Action::Equip
    } else if sandbox || price == 0. {
        Action::Free
    } else if balance >= price {
        Action::Buy
    } else {
        Action::CannotAfford
    }
}

fn action_for(e: &ForestEconomy, i: usize, tool: &ForestTool) -> Action {
    row_action(
        tool.supported,
        e.selected_index() == i,
        e.is_owned(i),
        e.sandbox(),
        tool.price as f64,
        e.balance(),
    )
}

fn action_text(action: Action, price: f64) -> String {
    match action {
        Action::Unavailable => "NOCH NICHT VERFÜGBAR".into(),
        Action::Equipped => "AUSGERÜSTET".into(),
        Action::Equip => "AUSRÜSTEN".into(),
        Action::Free => "KOSTENLOS NEHMEN".into(),
        Action::Buy => format!("KAUFEN  {}", currency(price)),
        Action::CannotAfford => format!("ZU WENIG  ·  {}", currency(price)),
    }
}

fn setup(mut commands: Commands, assets: Res<AssetServer>, economy: Res<ForestEconomy>) {
    let regular = assets.load::<Font>("fonts/FiraSans-Regular.ttf");
    let bold = assets.load::<Font>("fonts/FiraSans-Bold.ttf");

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(20.),
                top: px(20.),
                width: px(300.),
                height: px(92.),
                padding: UiRect {
                    left: px(73.),
                    right: px(12.),
                    top: px(8.),
                    bottom: px(8.),
                },
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                row_gap: px(2.),
                ..default()
            },
            ImageNode::new(assets.load("studio/cozy/hud/pouch.png")),
            GlobalZIndex(2),
        ))
        .with_children(|p| {
            p.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    left: px(100.),
                    top: px(11.),
                    ..default()
                },
                Text::new("TEAMKASSE"),
                TextFont::from_font_size(13.).with_font(regular.clone()),
                TextColor(INK),
            ));
            p.spawn((
                Label::Wallet,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(100.),
                    top: px(34.),
                    ..default()
                },
                Text::new("0,00"),
                TextFont::from_font_size(26.).with_font(bold.clone()),
                TextColor(INK),
            ));
        });

    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                right: px(20.),
                bottom: px(22.),
                width: px(310.),
                padding: UiRect::all(px(13.)),
                flex_direction: FlexDirection::Column,
                row_gap: px(4.),
                border_radius: BorderRadius::all(px(12.)),
                ..default()
            },
            BackgroundColor(TEAL),
            GlobalZIndex(2),
        ))
        .with_children(|p| {
            p.spawn((
                Text::new("WÄRME-WERKZEUG"),
                TextFont::from_font_size(13.).with_font(regular.clone()),
                TextColor(PAPER),
            ));
            p.spawn((
                Label::Tool,
                Text::new(""),
                TextFont::from_font_size(20.).with_font(bold.clone()),
                TextColor(PAPER),
            ));
            p.spawn((
                Label::Hint,
                Text::new(""),
                TextFont::from_font_size(15.).with_font(regular.clone()),
                TextColor(PAPER),
            ));
        });

    commands.spawn((
        Overlay, GlobalZIndex(100),
        Node {
            position_type: PositionType::Absolute, width: percent(100.), height: percent(100.),
            display: Display::None, align_items: AlignItems::Center, justify_content: JustifyContent::Center, ..default()
        }, BackgroundColor(Color::srgba(0.05, 0.16, 0.16, 0.82)),
    )).with_children(|back| {
        back.spawn((
            Node {
                width: percent(94.), max_width: px(940.), max_height: percent(97.),
                flex_direction: FlexDirection::Column, row_gap: px(9.), padding: UiRect::all(px(19.)),
                border_radius: BorderRadius::all(px(19.)), ..default()
            }, BackgroundColor(PAPER),
        )).with_children(|card| {
            card.spawn(Node {
                width: percent(100.), align_items: AlignItems::Center, justify_content: JustifyContent::SpaceBetween, ..default()
            }).with_children(|header| {
                header.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(2.), ..default() })
                    .with_children(|titles| {
                        titles.spawn((Text::new("HEIMATBASIS  /  WERKBANK"), TextFont::from_font_size(15.).with_font(regular.clone()), TextColor(GOLD)));
                        titles.spawn((Text::new("Wärme für den Wald"), TextFont::from_font_size(29.).with_font(bold.clone()), TextColor(INK)));
                    });
                header.spawn((Label::ShopBalance, Text::new(""), TextFont::from_font_size(20.).with_font(bold.clone()), TextColor(INK)));
                header.spawn((
                    NativeButton, Hovered::default(), CloseButton,
                    Node { padding: UiRect::axes(px(18.), px(9.)), border_radius: BorderRadius::all(px(9.)), ..default() },
                    BackgroundColor(TEAL),
                )).with_children(|button| { button.spawn((Text::new("Schließen  [Esc]"), TextFont::from_font_size(17.).with_font(bold.clone()), TextColor(PAPER))); });
            });
            card.spawn((Text::new("Taue den Wald auf, verdiene Münzen und rüste neue Werkzeuge aus."), TextFont::from_font_size(16.).with_font(regular.clone()), TextColor(INK)));
            card.spawn(Node { width: percent(100.), column_gap: px(9.), ..default() }).with_children(|grid| {
                let split = economy.tools().len().div_ceil(2);
                for (start, end) in [(0, split), (split, economy.tools().len())] {
                    grid.spawn(Node { flex_grow: 1., flex_basis: px(0.), flex_direction: FlexDirection::Column, row_gap: px(5.), ..default() }).with_children(|column| {
                        for i in start..end {
                            column.spawn((
                                NativeButton, Hovered::default(), ShopRow(i),
                                Node {
                                    min_height: px(50.), width: percent(100.), padding: UiRect::axes(px(10.), px(5.)),
                                    justify_content: JustifyContent::SpaceBetween, align_items: AlignItems::Center,
                                    border_radius: BorderRadius::all(px(8.)), ..default()
                                },
                                BackgroundColor(Color::srgb(0.94, 0.86, 0.67)),
                            )).with_children(|row| {
                                row.spawn(Node { flex_direction: FlexDirection::Column, row_gap: px(1.), ..default() }).with_children(|left| {
                                    left.spawn((Label::RowName(i), Text::new(""), TextFont::from_font_size(17.).with_font(bold.clone()), TextColor(INK)));
                                    left.spawn((Label::RowStats(i), Text::new(""), TextFont::from_font_size(13.).with_font(regular.clone()), TextColor(MUTED)));
                                });
                                row.spawn((Label::RowAction(i), Text::new(""), TextFont::from_font_size(13.).with_font(bold.clone()), TextColor(TEAL)));
                            });
                        }
                    });
                }
            });
            card.spawn((Label::Status, Text::new(""), TextFont::from_font_size(16.).with_font(bold.clone()), TextColor(GOLD)));
            card.spawn((Text::new("Maus oder Tab / Pfeiltasten: Werkzeug wählen  ·  Enter: Aktion  ·  B / Esc: schließen"), TextFont::from_font_size(14.).with_font(regular.clone()), TextColor(MUTED)));
        });
    });
}

fn activate(index: usize, shop: &mut ShopState, economy: &mut ForestEconomy) {
    let Some(tool) = economy.tools().get(index) else {
        return;
    };
    let name = tool.name.to_string();
    let action = action_for(economy, index, tool);
    shop.focus = index;
    shop.status = match action {
        Action::Unavailable => format!("{name}: für diese Spielwelt noch nicht verfügbar."),
        Action::CannotAfford => format!("Für {name} fehlen noch Münzen."),
        Action::Equipped => format!("{name} ist bereits ausgerüstet."),
        Action::Equip => {
            if economy.select(index) {
                format!("{name} ausgerüstet.")
            } else {
                format!("{name} konnte nicht ausgerüstet werden.")
            }
        }
        Action::Buy | Action::Free => match economy.purchase(index) {
            Ok(_) if economy.is_owned(index) => {
                if economy.select(index) {
                    format!("{name} gekauft und ausgerüstet.")
                } else {
                    format!("{name} gekauft; wähle es zum Ausrüsten erneut.")
                }
            }
            Ok(_) => format!("{name} konnte nicht gekauft werden."),
            Err(reason) => reason,
        },
    };
    println!(
        "FOREST_SHOP_ACTION index={index} action={action:?} owned={} selected={} balance={:.2}",
        economy.is_owned(index),
        economy.selected_index(),
        economy.balance()
    );
}

fn input(
    keys: Res<ButtonInput<KeyCode>>,
    players: Query<&Transform, With<Player>>,
    mut shop: ResMut<ShopState>,
    mut economy: ResMut<ForestEconomy>,
    rows: Query<&ShopRow, Added<Pressed>>,
    close: Query<(), (With<CloseButton>, Added<Pressed>)>,
) {
    if keys.just_pressed(KeyCode::KeyB) {
        if shop.open {
            shop.open = false;
        } else if economy.sandbox() || base_distance(&players).is_some_and(|d| d <= SHOP_RADIUS) {
            shop.open = true;
            shop.focus = economy.selected_index();
            shop.status.clear();
        }
        return;
    }
    if !shop.open {
        shop.pending = None;
        return;
    }
    if keys.just_pressed(KeyCode::Escape) || !close.is_empty() {
        shop.open = false;
        shop.pending = None;
        return;
    }
    let count = economy.tools().len();
    if count == 0 {
        return;
    }
    let split = count.div_ceil(2);
    shop.focus = shop.focus.min(count - 1);
    if keys.just_pressed(KeyCode::Tab) {
        let backward = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
        shop.focus = (shop.focus + if backward { count - 1 } else { 1 }) % count;
    }
    if keys.just_pressed(KeyCode::ArrowDown) {
        shop.focus = (shop.focus + 1) % count;
    }
    if keys.just_pressed(KeyCode::ArrowUp) {
        shop.focus = (shop.focus + count - 1) % count;
    }
    if keys.just_pressed(KeyCode::ArrowRight) || keys.just_pressed(KeyCode::ArrowLeft) {
        shop.focus = (shop.focus + split) % count;
    }
    let mut activate_index = shop.pending.take();
    if keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter) {
        activate_index = Some(shop.focus);
    }
    for row in &rows {
        activate_index = Some(row.0);
    }
    if let Some(i) = activate_index {
        activate(i, &mut shop, &mut economy);
    }
}

fn refresh(
    shop: Res<ShopState>,
    economy: Res<ForestEconomy>,
    players: Query<&Transform, With<Player>>,
    mut overlay: Single<&mut Node, With<Overlay>>,
    mut labels: Query<(&Label, &mut Text, &mut TextColor)>,
    mut rows: Query<(&ShopRow, &Hovered, &mut BackgroundColor)>,
) {
    let display = if shop.open {
        Display::Flex
    } else {
        Display::None
    };
    if overlay.display != display {
        overlay.display = display;
    }
    let balance = if economy.sandbox() {
        "∞  ·  Sandbox".to_string()
    } else {
        currency(economy.balance())
    };
    let selected = economy.selected();
    for (label, mut t, mut color) in &mut labels {
        let (value, tint) = match *label {
            Label::Wallet => (balance.clone(), INK),
            Label::Tool => (
                format!("{}  ·  {:.2} m²/s", selected.name, selected.area_per_s),
                PAPER,
            ),
            Label::Hint => {
                let distance = base_distance(&players).unwrap_or(f32::INFINITY);
                let text = if economy.sandbox() || distance <= SHOP_RADIUS {
                    "[B] Werkbank öffnen".into()
                } else {
                    format!("Werkbank {:.0} m  ·  B an der Basis", distance)
                };
                (text, PAPER)
            }
            Label::ShopBalance => (format!("Teamkasse  {balance}"), INK),
            Label::Status => (
                if shop.status.is_empty() {
                    "Wähle ein Werkzeug.".into()
                } else {
                    shop.status.clone()
                },
                GOLD,
            ),
            Label::RowName(i) => (economy.tools()[i].name.to_string(), INK),
            Label::RowStats(i) => {
                let tool = &economy.tools()[i];
                (
                    if tool.supported {
                        format!(
                            "{:.2} m²/s  ·  {:.1} m Reichweite",
                            tool.area_per_s, tool.reach_m
                        )
                    } else {
                        "In Waldplanet noch nicht freigegeben".into()
                    },
                    MUTED,
                )
            }
            Label::RowAction(i) => {
                let tool = &economy.tools()[i];
                let action = action_for(&economy, i, tool);
                (
                    action_text(action, tool.price as f64),
                    match action {
                        Action::Unavailable | Action::CannotAfford => MUTED,
                        Action::Equipped => GOLD,
                        _ => TEAL,
                    },
                )
            }
        };
        if t.0 != value {
            t.0 = value;
        }
        if color.0 != tint {
            color.0 = tint;
        }
    }
    for (row, interaction, mut background) in &mut rows {
        let color = if shop.focus == row.0 && shop.open {
            Color::srgb(0.80, 0.86, 0.64)
        } else if interaction.get() {
            Color::srgb(0.92, 0.82, 0.52)
        } else if economy.selected_index() == row.0 {
            Color::srgb(0.87, 0.91, 0.72)
        } else {
            Color::srgb(0.94, 0.86, 0.67)
        };
        if background.0 != color {
            background.0 = color;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unavailable_never_purchases_even_in_sandbox() {
        assert_eq!(
            row_action(false, false, false, true, 10., 0.),
            Action::Unavailable
        );
    }
    #[test]
    fn actual_affordance_and_equipping() {
        assert_eq!(
            row_action(true, false, false, false, 10., 9.99),
            Action::CannotAfford
        );
        assert_eq!(row_action(true, false, false, false, 10., 10.), Action::Buy);
        assert_eq!(row_action(true, false, false, true, 10., 0.), Action::Free);
        assert_eq!(row_action(true, false, true, false, 10., 0.), Action::Equip);
        assert_eq!(
            row_action(true, true, true, false, 10., 0.),
            Action::Equipped
        );
    }
    #[test]
    fn money_display_is_localized() {
        assert_eq!(currency(12.5), "12,50");
    }
}
