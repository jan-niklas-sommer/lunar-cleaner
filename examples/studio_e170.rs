//! Native Bevy/Lunex localization specimen. No live-game registry or side effects.
#[path = "../src/studio/locale.rs"]
mod locale;
use bevy::{
    app::AppExit,
    asset::{AssetPlugin, LoadState},
    ecs::hierarchy::ChildSpawnerCommands,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    text::TextLayoutInfo,
    ui::{ComputedNode, InteractionDisabled, UiGlobalTransform},
    ui_widgets::Button,
    window::{PresentMode, PrimaryWindow},
};
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiLunexPlugins, UiSystems};
use locale::{Catalog, Language, MetricUnit, MoneyStyle, Value};
use std::path::PathBuf;

const SURFACE: Color = Color::srgba(0.028, 0.063, 0.094, 0.97);
const CARD: Color = Color::srgba(0.067, 0.128, 0.172, 0.96);
const INK: Color = Color::srgb(0.94, 0.97, 0.99);
const MUTED: Color = Color::srgb(0.66, 0.77, 0.83);
const ICE: Color = Color::srgb(0.50, 0.86, 0.96);
const WARM: Color = Color::srgb(1.0, 0.69, 0.34);
const LINE: Color = Color::srgb(0.21, 0.38, 0.45);
const DARK: Color = Color::srgb(0.055, 0.091, 0.11);

#[derive(Resource)]
struct Probe {
    cat: Catalog,
    lang: Language,
    page: String,
    out: PathBuf,
    frames: u32,
    requested: bool,
    failed: bool,
}
#[derive(Resource, Clone)]
struct Faces {
    body: Handle<Font>,
    bold: Handle<Font>,
    mono: Handle<Font>,
}
#[derive(Resource, Default)]
struct Images(Vec<Handle<Image>>);
#[derive(Component)]
struct Shell;
#[derive(Component)]
struct Viewport;
#[derive(Component)]
struct Bounds;
#[derive(Component)]
struct CheckText(String);
#[derive(Component)]
struct CheckControl(String);
fn main() -> AppExit {
    let mut args = std::env::args().skip(1);
    let code = args.next().expect("de|en|--self-test");
    if code == "--self-test" {
        locale::run_self_tests();
        return AppExit::Success;
    }
    let lang = Language::from_code(&code).unwrap();
    let page = args.next().expect("home|coop|shop|hud|stress");
    assert!(matches!(
        page.as_str(),
        "home" | "coop" | "shop" | "hud" | "stress"
    ));
    let out = PathBuf::from(args.next().expect("fresh absolute output PNG"));
    assert!(out.is_absolute() && !out.exists() && out.parent().is_some_and(|p| p.is_dir()));
    let assets = std::env::current_dir().unwrap().join("assets");
    assert!(assets.join("fonts/FiraSans-Regular.ttf").is_file());
    App::new()
        .insert_resource(ClearColor(Color::srgb(0.020, 0.043, 0.066)))
        .insert_resource(Probe {
            cat: Catalog::proposals().unwrap(),
            lang,
            page,
            out,
            frames: 0,
            requested: false,
            failed: false,
        })
        .init_resource::<Images>()
        .add_plugins(
            DefaultPlugins
                .set(AssetPlugin {
                    file_path: assets.to_string_lossy().into_owned(),
                    ..default()
                })
                .set(WindowPlugin {
                    primary_window: Some(Window {
                        title: "E170 · native locale review".into(),
                        resolution: (853u32, 480u32).into(),
                        present_mode: PresentMode::AutoVsync,
                        ..default()
                    }),
                    ..default()
                }),
        )
        .add_plugins(UiLunexPlugins)
        .add_systems(Startup, setup)
        .add_systems(Update, viewport)
        .add_systems(PostUpdate, apply_shell.after(UiSystems::Compute))
        .add_systems(Last, capture)
        .run()
}
fn tx(p: &Probe, key: &str) -> String {
    p.cat.text(key, p.lang).unwrap_or_else(|e| panic!("{e}"))
}
fn tr(p: &Probe, k: &str, a: &[(&str, Value<'_>)]) -> String {
    p.cat.render(k, p.lang, a).unwrap_or_else(|e| panic!("{e}"))
}
fn money(v: f64, p: &Probe) -> String {
    locale::money(v, MoneyStyle::Ledger, p.lang).unwrap()
}
fn txt(
    parent: &mut ChildSpawnerCommands,
    faces: &Faces,
    text: impl Into<String>,
    size: f32,
    color: Color,
    bold: bool,
) {
    let text = text.into();
    parent.spawn((
        CheckText(text.clone()),
        Text::new(text),
        TextFont::from_font_size(size).with_font(if bold {
            faces.bold.clone()
        } else {
            faces.body.clone()
        }),
        TextColor(color),
        Node {
            min_width: px(0.),
            max_width: percent(100.),
            flex_shrink: 0.,
            ..default()
        },
    ));
}
fn mono(
    parent: &mut ChildSpawnerCommands,
    f: &Faces,
    text: impl Into<String>,
    size: f32,
    color: Color,
) {
    let text = text.into();
    parent.spawn((
        CheckText(text.clone()),
        Text::new(text),
        TextLayout::no_wrap(),
        TextFont::from_font_size(size).with_font(f.mono.clone()),
        TextColor(color),
        Node {
            flex_shrink: 0.,
            ..default()
        },
    ));
}
fn icon(
    parent: &mut ChildSpawnerCommands,
    server: &AssetServer,
    loaded: &mut Images,
    path: &str,
    size: f32,
) {
    let img: Handle<Image> = server.load(path.to_owned());
    loaded.0.push(img.clone());
    parent.spawn((
        ImageNode::new(img),
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.,
            ..default()
        },
    ));
}
fn card_node() -> Node {
    Node {
        flex_direction: FlexDirection::Column,
        row_gap: px(6.),
        padding: UiRect::all(px(13.)),
        border: UiRect::all(px(1.)),
        border_radius: BorderRadius::all(px(6.)),
        flex_grow: 1.,
        flex_basis: px(0.),
        min_width: px(0.),
        ..default()
    }
}
fn row_node() -> Node {
    Node {
        width: percent(100.),
        column_gap: px(8.),
        align_items: AlignItems::Center,
        ..default()
    }
}
fn control(
    parent: &mut ChildSpawnerCommands,
    f: &Faces,
    s: impl Into<String>,
    primary: bool,
    fill: bool,
) {
    control_state(parent, f, s, primary, fill, false);
}
fn control_state(
    parent: &mut ChildSpawnerCommands,
    f: &Faces,
    s: impl Into<String>,
    primary: bool,
    fill: bool,
    disabled: bool,
) {
    let s = s.into();
    let mut button = parent.spawn((
        Button,
        CheckControl(s.clone()),
        Node {
            min_height: px(38.),
            width: if fill { percent(100.) } else { Val::Auto },
            min_width: px(44.),
            max_width: percent(100.),
            padding: UiRect::axes(px(14.), px(7.)),
            border: UiRect::all(px(2.)),
            border_radius: BorderRadius::all(px(4.)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_shrink: 0.,
            ..default()
        },
        BackgroundColor(if disabled {
            Color::srgb(0.095, 0.135, 0.16)
        } else if primary {
            WARM
        } else {
            CARD
        }),
        BorderColor::all(if disabled {
            Color::srgb(0.20, 0.27, 0.31)
        } else if primary {
            WARM
        } else {
            LINE
        }),
    ));
    if disabled {
        button.insert(InteractionDisabled);
    }
    button.with_children(|c| {
        c.spawn((
            CheckText(s.clone()),
            Text::new(s),
            TextLayout::no_wrap(),
            TextFont::from_font_size(17.).with_font(f.body.clone()),
            TextColor(if disabled {
                Color::srgb(0.52, 0.60, 0.64)
            } else if primary {
                DARK
            } else {
                INK
            }),
            Node {
                flex_shrink: 0.,
                ..default()
            },
        ));
    });
}
fn field(parent: &mut ChildSpawnerCommands, f: &Faces, label: &str, val: &str) {
    txt(parent, f, label, 15., ICE, false);
    parent
        .spawn((
            Node {
                width: percent(100.),
                padding: UiRect::all(px(9.)),
                min_height: px(35.),
                border: UiRect::all(px(1.)),
                border_radius: BorderRadius::all(px(4.)),
                ..default()
            },
            BackgroundColor(Color::srgb(0.035, 0.08, 0.12)),
            BorderColor::all(LINE),
        ))
        .with_children(|c| mono(c, f, val, 15., INK));
}
fn setup(
    mut commands: Commands,
    server: Res<AssetServer>,
    p: Res<Probe>,
    mut loaded: ResMut<Images>,
) {
    let f = Faces {
        body: server.load("fonts/FiraSans-Regular.ttf"),
        bold: server.load("fonts/FiraSans-Bold.ttf"),
        mono: server.load("fonts/FiraMono-Medium.ttf"),
    };
    commands.insert_resource(f.clone());
    commands.spawn(Camera2d);
    commands
        .spawn((
            UiLayoutRoot::new_2d(),
            Dimension::from((853., 480.)),
            Viewport,
        ))
        .with_children(|root| {
            root.spawn((
                Bounds,
                UiLayout::boundary()
                    .pos1(Ab(14.))
                    .pos2(Rl(100.) - Ab(14.))
                    .pack(),
            ));
        });
    commands
        .spawn(Node {
            width: percent(100.),
            height: percent(100.),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..default()
        })
        .with_children(|root| {
            root.spawn((
                Shell,
                Node {
                    width: px(825.),
                    max_height: px(452.),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(7.),
                    padding: UiRect::all(px(12.)),
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::all(px(8.)),
                    ..default()
                },
                BackgroundColor(SURFACE),
                BorderColor::all(LINE),
            ))
            .with_children(|panel| {
                panel.spawn(row_node()).with_children(|top| {
                    top.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        min_width: px(0.),
                        flex_grow: 1.,
                        row_gap: px(1.),
                        ..default()
                    })
                    .with_children(|title| {
                        mono(
                            title,
                            &f,
                            format!(
                                "E170 / {} / {}",
                                p.lang.code().to_uppercase(),
                                if p.lang == Language::De {
                                    "LAYOUTPROBE"
                                } else {
                                    "LAYOUT PROOF"
                                }
                            ),
                            12.,
                            ICE,
                        );
                        let heading = match p.page.as_str() {
                            "home" => tx(&p, "home.title"),
                            "coop" => tx(&p, "coop.join.title"),
                            "shop" => tx(&p, "shop.title"),
                            "hud" => tx(&p, "hud.planet"),
                            _ => tx(&p, "common.button.settings"),
                        };
                        txt(title, &f, heading, 29., INK, true);
                    });
                    if p.page == "shop" {
                        mono(
                            top,
                            &f,
                            format!("{}  {}", tx(&p, "shop.account"), money(0.30, &p)),
                            15.,
                            ICE,
                        );
                        control(top, &f, tx(&p, "shop.button.close"), false, false);
                    } else {
                        icon(
                            top,
                            &server,
                            &mut loaded,
                            "ui/svg/heater/raster/erklaeren-96.png",
                            48.,
                        );
                    }
                });
                match p.page.as_str() {
                    "home" => home(panel, &f, &p),
                    "coop" => coop(panel, &f, &p),
                    "shop" => shop(panel, &f, &p, &server, &mut loaded),
                    "hud" => hud(panel, &f, &p, &server, &mut loaded),
                    _ => stress(panel, &f, &p),
                }
            });
        });
}
fn home(panel: &mut ChildSpawnerCommands, f: &Faces, p: &Probe) {
    txt(panel, f, tx(p, "home.subtitle"), 19., INK, true);
    panel
        .spawn((Node {
            width: percent(100.),
            column_gap: px(10.),
            align_items: AlignItems::Stretch,
            ..default()
        },))
        .with_children(|body| {
            body.spawn((card_node(), BackgroundColor(CARD), BorderColor::all(LINE)))
                .with_children(|left| {
                    mono(left, f, tx(p, "home.mission"), 14., ICE);
                    control(left, f, tx(p, "home.button.solo"), true, true);
                    control(left, f, tx(p, "home.button.resume_save"), false, true);
                    control(left, f, tx(p, "home.button.new_solo"), false, true);
                    txt(left, f, tx(p, "home.offline_help"), 15., MUTED, false);
                });
            body.spawn((card_node(), BackgroundColor(CARD), BorderColor::all(LINE)))
                .with_children(|right| {
                    mono(right, f, tx(p, "home.coop"), 14., ICE);
                    control(right, f, tx(p, "coop.button.host"), false, true);
                    control(right, f, tx(p, "home.button.join_invite"), false, true);
                    txt(right, f, tx(p, "coop.host.subtitle"), 17., INK, false);
                    txt(right, f, tx(p, "coop.join.subtitle"), 15., MUTED, false);
                });
        });
    panel.spawn(row_node()).with_children(|foot| {
        control(foot, f, tx(p, "common.button.settings"), false, false);
        control(foot, f, tx(p, "common.button.quit"), false, false);
        mono(foot, f, tx(p, "home.keys"), 12., ICE);
    });
}
fn coop(panel: &mut ChildSpawnerCommands, f: &Faces, p: &Probe) {
    panel
        .spawn((Node {
            width: percent(100.),
            column_gap: px(10.),
            align_items: AlignItems::Stretch,
            ..default()
        },))
        .with_children(|row| {
            row.spawn((card_node(), BackgroundColor(CARD), BorderColor::all(LINE)))
                .with_children(|left| {
                    mono(left, f, tx(p, "coop.join.caption"), 14., ICE);
                    txt(left, f, tx(p, "coop.join.paste_help"), 15., MUTED, false);
                    field(
                        left,
                        f,
                        &tx(p, "coop.address.label"),
                        "example.invalid:7777",
                    );
                    field(left, f, &tx(p, "coop.code.label"), "TEST-12AB");
                    control(left, f, tx(p, "coop.button.join"), true, true);
                    txt(left, f, tx(p, "coop.join.keep_input"), 14., MUTED, false);
                });
            row.spawn((card_node(), BackgroundColor(CARD), BorderColor::all(LINE)))
                .with_children(|right| {
                    mono(right, f, tx(p, "coop.host.caption"), 14., ICE);
                    txt(right, f, tx(p, "coop.host.help"), 15., MUTED, false);
                    control(right, f, tx(p, "coop.button.new_host"), false, true);
                    control_state(
                        right,
                        f,
                        tx(p, "coop.button.copy_online"),
                        false,
                        true,
                        true,
                    );
                    control_state(
                        right,
                        f,
                        tx(p, "coop.button.no_valid_code"),
                        false,
                        true,
                        true,
                    );
                    control(right, f, tx(p, "coop.button.restart_tunnel"), false, true);
                    txt(right, f, tx(p, "coop.tunnel.local_only"), 14., MUTED, false);
                });
        });
    panel.spawn(row_node()).with_children(|foot| {
        control(foot, f, tx(p, "common.button.back"), false, false);
        mono(foot, f, tx(p, "coop.join.keys"), 13., ICE);
    });
}
fn shop(
    panel: &mut ChildSpawnerCommands,
    f: &Faces,
    p: &Probe,
    server: &AssetServer,
    loaded: &mut Images,
) {
    panel
        .spawn(Node {
            width: percent(100.),
            column_gap: px(6.),
            row_gap: px(5.),
            flex_wrap: FlexWrap::Wrap,
            ..default()
        })
        .with_children(|tabs| {
            for k in [
                "shop.tab.tools",
                "shop.tab.equipment",
                "shop.tab.vehicles",
                "shop.tab.supply",
                "shop.tab.automation",
            ] {
                control(tabs, f, tx(p, k), k == "shop.tab.tools", false);
            }
        });
    txt(panel, f, tx(p, "shop.tools_help"), 15., MUTED, false);
    for (i, key, image, rate) in [
        (
            0,
            "catalog.feuerstock",
            "ui/svg/equipment/raster/feuerstock-96.png",
            0.06,
        ),
        (
            1,
            "catalog.doppel_unkrautbrenner",
            "ui/svg/equipment/raster/doppel_unkrautbrenner-96.png",
            3.25,
        ),
    ] {
        let title = tx(p, key);
        let stats = tr(
            p,
            "shop.area_compare",
            &[
                ("before", Value::Number(0.01)),
                ("after", Value::Number(rate)),
                ("gain", Value::Number(rate / 0.01)),
            ],
        );
        panel
            .spawn((
                Node {
                    width: percent(100.),
                    column_gap: px(12.),
                    align_items: AlignItems::Center,
                    padding: UiRect::axes(px(12.), px(9.)),
                    border: UiRect::all(px(1.)),
                    border_radius: BorderRadius::all(px(5.)),
                    ..default()
                },
                BackgroundColor(CARD),
                BorderColor::all(LINE),
            ))
            .with_children(|card| {
                icon(card, server, loaded, image, 52.);
                card.spawn(Node {
                    width: percent(51.),
                    min_width: px(0.),
                    flex_direction: FlexDirection::Column,
                    row_gap: px(4.),
                    ..default()
                })
                .with_children(|details| {
                    txt(details, f, title, 19., INK, true);
                    txt(details, f, stats, 15., MUTED, false);
                });
                card.spawn(Node {
                    flex_direction: FlexDirection::Column,
                    row_gap: px(3.),
                    flex_grow: 1.,
                    min_width: px(0.),
                    ..default()
                })
                .with_children(|action| {
                    control_state(action, f, tx(p, "shop.button.buy"), i == 0, true, i != 0);
                    let price = tr(
                        p,
                        "shop.quote.price",
                        &[(
                            "price",
                            Value::Money(if i == 0 { 0.3 } else { 987.13 }, MoneyStyle::ExactPrice),
                        )],
                    );
                    if i == 0 {
                        txt(
                            action,
                            f,
                            tr(p, "shop.quote.covered", &[("price", Value::Text(&price))]),
                            15.,
                            ICE,
                            false,
                        );
                    } else {
                        txt(action, f, price, 15., WARM, false);
                        txt(action, f, tx(p, "shop.error.afford"), 14., MUTED, false);
                    }
                });
            });
    }
    mono(panel, f, tx(p, "shop.footer"), 13., ICE);
}
fn hud(
    panel: &mut ChildSpawnerCommands,
    f: &Faces,
    p: &Probe,
    server: &AssetServer,
    loaded: &mut Images,
) {
    panel
        .spawn((Node {
            width: percent(100.),
            column_gap: px(10.),
            align_items: AlignItems::Stretch,
            ..default()
        },))
        .with_children(|body| {
            body.spawn((card_node(), BackgroundColor(CARD), BorderColor::all(LINE)))
                .with_children(|left| {
                    mono(left, f, tx(p, "hud.money"), 14., ICE);
                    txt(left, f, money(0.125, p), 27., WARM, true);
                    txt(
                        left,
                        f,
                        tr(
                            p,
                            "hud.recent_money",
                            &[("money", Value::Money(0.0043, MoneyStyle::Balance))],
                        ),
                        16.,
                        MUTED,
                        false,
                    );
                    let area = locale::quantity(9652.1, MetricUnit::Area, p.lang).unwrap();
                    let volume = locale::quantity(0.0002, MetricUnit::Volume, p.lang).unwrap();
                    txt(
                        left,
                        f,
                        tr(p, "hud.area.cleared", &[("area", Value::Raw(&area))]),
                        17.,
                        INK,
                        false,
                    );
                    txt(
                        left,
                        f,
                        tr(p, "hud.volume.removed", &[("volume", Value::Raw(&volume))]),
                        17.,
                        INK,
                        false,
                    );
                    txt(
                        left,
                        f,
                        tr(
                            p,
                            "hud.field.total",
                            &[("completed", Value::Int(12)), ("total", Value::Int(4842))],
                        ),
                        17.,
                        INK,
                        false,
                    );
                    txt(
                        left,
                        f,
                        p.cat.completed(p.lang, 1, 77).unwrap(),
                        18.,
                        ICE,
                        true,
                    );
                    txt(
                        left,
                        f,
                        p.cat.completed(p.lang, 3, 77).unwrap(),
                        18.,
                        WARM,
                        true,
                    );
                });
            body.spawn((card_node(), BackgroundColor(CARD), BorderColor::all(LINE)))
                .with_children(|right| {
                    let item = tx(p, "catalog.feuerstock");
                    mono(
                        right,
                        f,
                        tr(p, "hud.upgrade.next", &[("item", Value::Text(&item))]),
                        14.,
                        ICE,
                    );
                    right.spawn(row_node()).with_children(|next| {
                        icon(
                            next,
                            server,
                            loaded,
                            "ui/svg/equipment/raster/feuerstock-96.png",
                            48.,
                        );
                        mono(
                            next,
                            f,
                            tr(
                                p,
                                "hud.upgrade.progress",
                                &[
                                    ("have", Value::Money(0.125, MoneyStyle::Balance)),
                                    ("need", Value::Money(0.3, MoneyStyle::ExactPrice)),
                                ],
                            ),
                            18.,
                            INK,
                        );
                    });
                    txt(right, f, tx(p, "onboarding.hangar"), 16., MUTED, false);
                    txt(right, f, tx(p, "onboarding.first_mission"), 16., INK, false);
                    txt(
                        right,
                        f,
                        tr(
                            p,
                            "onboarding.first_buy_area",
                            &[
                                ("area", Value::Number(0.175)),
                                ("rate", Value::Number(0.01)),
                            ],
                        ),
                        15.,
                        ICE,
                        false,
                    );
                });
        });
    mono(
        panel,
        f,
        tr(
            p,
            "hud.tool.selected",
            &[("name", Value::Text(&tx(p, "catalog.atem")))],
        ),
        16.,
        WARM,
    );
}
fn stress(panel: &mut ChildSpawnerCommands, f: &Faces, p: &Probe) {
    txt(
        panel,
        f,
        if p.lang == Language::De {
            "Lange Beschriftungen · gleiche Schriftgröße · keine Abkürzungen"
        } else {
            "Long action labels · same font size · no truncation"
        },
        16.,
        MUTED,
        false,
    );
    panel
        .spawn((Node {
            width: percent(100.),
            column_gap: px(10.),
            align_items: AlignItems::Stretch,
            ..default()
        },))
        .with_children(|body| {
            body.spawn((card_node(), BackgroundColor(CARD), BorderColor::all(LINE)))
                .with_children(|left| {
                    mono(left, f, tx(p, "pause.title"), 14., ICE);
                    for k in [
                        "pause.button.save",
                        "home.button.resume_save",
                        "coop.button.no_valid_code",
                        "coop.button.copy_local",
                        "coop.button.copy_online",
                    ] {
                        control(left, f, tx(p, k), false, true);
                    }
                });
            body.spawn((card_node(), BackgroundColor(CARD), BorderColor::all(LINE)))
                .with_children(|right| {
                    mono(right, f, tx(p, "shop.title"), 14., ICE);
                    for k in [
                        "coop.button.restart_tunnel",
                        "shop.tab.automation",
                        "shop.button.assign_field",
                        "shop.button.site",
                    ] {
                        control(right, f, tx(p, k), false, true);
                    }
                    control(
                        right,
                        f,
                        tr(
                            p,
                            "shop.button.build_price",
                            &[
                                ("price", Value::Money(12500.125, MoneyStyle::ExactPrice)),
                                (
                                    "unit",
                                    Value::Text(if p.lang == Language::De {
                                        " pro m"
                                    } else {
                                        " per m"
                                    }),
                                ),
                            ],
                        ),
                        true,
                        true,
                    );
                });
        });
    txt(panel, f, tx(p, "settings.heater"), 17., ICE, false);
}
fn viewport(
    w: Query<&Window, With<PrimaryWindow>>,
    mut root: Query<&mut Dimension, With<Viewport>>,
) {
    if let (Ok(w), Ok(mut r)) = (w.single(), root.single_mut()) {
        **r = Vec2::new(w.width(), w.height());
    }
}
fn apply_shell(bounds: Query<&Dimension, With<Bounds>>, mut shell: Query<&mut Node, With<Shell>>) {
    if let (Ok(b), Ok(mut s)) = (bounds.single(), shell.single_mut()) {
        if b.x > 100. && b.y > 100. {
            s.width = px(b.x.min(1120.));
            s.max_height = px(b.y);
        }
    }
}
fn capture(
    mut p: ResMut<Probe>,
    w: Query<&Window, With<PrimaryWindow>>,
    texts: Query<(
        &CheckText,
        &ComputedNode,
        &TextLayoutInfo,
        &UiGlobalTransform,
    )>,
    controls: Query<(&CheckControl, &ComputedNode, &UiGlobalTransform, &Children)>,
    node_info: Query<(&ComputedNode, &UiGlobalTransform, Option<&TextLayoutInfo>)>,
    shell: Query<(&ComputedNode, &UiGlobalTransform), With<Shell>>,
    faces: Option<Res<Faces>>,
    images: Res<Images>,
    server: Res<AssetServer>,
    mut cmd: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    p.frames += 1;
    if p.requested {
        if p.frames > 220 && p.out.is_file() {
            exit.write(if p.failed {
                AppExit::error()
            } else {
                AppExit::Success
            });
        }
        if p.frames > 500 && !p.out.is_file() {
            eprintln!("Missing native screenshot");
            exit.write(AppExit::error());
        }
        return;
    }
    if p.frames > 500 {
        eprintln!("Timeout loading fonts/icons");
        exit.write(AppExit::error());
        return;
    }
    if p.frames < 180 {
        return;
    }
    let Some(f) = faces else { return };
    if [&f.body, &f.bold, &f.mono]
        .iter()
        .any(|h| !matches!(server.load_state(h.id()), LoadState::Loaded))
        || images
            .0
            .iter()
            .any(|h| !matches!(server.load_state(h.id()), LoadState::Loaded))
    {
        return;
    }
    let w = w.single().unwrap();
    let extent = Vec2::new(w.physical_width() as f32, w.physical_height() as f32);
    let fit = |size: Vec2, at: Vec2, min: Vec2, max: Vec2| {
        (at - size * 0.5).cmpge(min - Vec2::splat(1.)).all()
            && (at + size * 0.5).cmple(max + Vec2::splat(1.)).all()
    };
    let mut errors = Vec::new();
    let (shell_node, shell_at) = shell.single().unwrap();
    let shell_lo = (shell_at.affine().translation - shell_node.size() * 0.5).max(Vec2::ZERO);
    let shell_hi = (shell_at.affine().translation + shell_node.size() * 0.5).min(extent);
    for (t, n, info, pose) in &texts {
        let pos = pose.affine().translation;
        // A shaped run may overhang its intrinsic layout by a few glyph pixels.
        // Check the union of node and ink extents against the actual panel/viewport,
        // not an arbitrary text-node width tolerance. Button contents are checked
        // separately against their real enclosing button bounds.
        let min = pos - n.size() * 0.5;
        let max = min + n.size().max(info.size);
        if info.glyphs.is_empty()
            || min.cmplt(shell_lo - Vec2::splat(1.)).any()
            || max.cmpgt(shell_hi + Vec2::splat(1.)).any()
        {
            errors.push(format!(
                "text {:?} node={:?} layout={:?} pos={:?}",
                t.0,
                n.size(),
                info.size,
                pos
            ));
        }
    }
    for (t, n, pose, children) in &controls {
        let pos = pose.affine().translation;
        let half = n.size() * 0.5;
        if !fit(n.size(), pos, shell_lo, shell_hi) {
            errors.push(format!("control outside viewport: {}", t.0));
        }
        for &e in children {
            if let Ok((child, at, info)) = node_info.get(e) {
                if !fit(
                    info.map_or(child.size(), |text| text.size.max(child.size())),
                    at.affine().translation,
                    pos - half,
                    pos + half,
                ) {
                    errors.push(format!("caption outside button: {}", t.0));
                }
            }
        }
    }
    println!(
        "E170 NATIVE layout lang={} case={} physical={}x{} logical={}x{} texts={} controls={} icons={} errors={}",
        p.lang.code(),
        p.page,
        w.physical_width(),
        w.physical_height(),
        w.width(),
        w.height(),
        texts.iter().count(),
        controls.iter().count(),
        images.0.len(),
        errors.len()
    );
    for e in &errors {
        eprintln!("LAYOUT ERROR {e}");
    }
    p.failed = !errors.is_empty();
    cmd.spawn(Screenshot::primary_window())
        .observe(save_to_disk(p.out.clone()));
    p.requested = true;
}
