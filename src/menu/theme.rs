//! EISPLANET / Stationskonsole. Gemeinsame, eigenständige Typografie und
//! Bedienzustaende fuer native Eingabeentitaeten im Lunex-Raster.
use crate::preferences::Preferences;
use bevy::{
    ecs::hierarchy::ChildSpawnerCommands,
    input_focus::InputFocus,
    picking::hover::Hovered,
    prelude::*,
    ui::{InteractionDisabled, Pressed, UiSystems},
};

pub const SURFACE: Color = Color::srgba(0.028, 0.063, 0.094, 0.97);
pub const CARD: Color = Color::srgba(0.067, 0.128, 0.172, 0.96);
pub const INK: Color = Color::srgb(0.94, 0.97, 0.99);
pub const MUTED: Color = Color::srgb(0.66, 0.77, 0.83);
pub const ICE: Color = Color::srgb(0.50, 0.86, 0.96);
pub const WARM: Color = Color::srgb(1.0, 0.69, 0.34);
pub const DANGER: Color = Color::srgb(1.0, 0.58, 0.50);
pub const LINE: Color = Color::srgb(0.21, 0.38, 0.45);
const DARK_INK: Color = Color::srgb(0.055, 0.091, 0.11);
const FILL: Color = Color::srgb(0.105, 0.20, 0.25);
const FIELD_FILL: Color = Color::srgb(0.035, 0.08, 0.12);
const DISABLED_FILL: Color = Color::srgb(0.095, 0.135, 0.16);
const DISABLED_INK: Color = Color::srgb(0.52, 0.60, 0.64);

/// Sans (Regular/Bold) für Handlung und Lesetext; Mono für Messwerte,
/// technische Bezeichner und Gerätestatus. Die Schriften kommen lokal mit.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeRole {
    Display,
    Heading,
    Body,
    Caption,
    Metric,
    Overline,
}
impl TypeRole {
    pub fn size(self) -> f32 {
        match self {
            Self::Display => 48.,
            Self::Heading => 24.,
            Self::Body => 17.,
            Self::Caption => 15.,
            Self::Metric => 17.,
            Self::Overline => 13.,
        }
    }
    pub fn color(self) -> Color {
        match self {
            Self::Display | Self::Heading | Self::Body | Self::Metric => INK,
            Self::Caption => MUTED,
            Self::Overline => ICE,
        }
    }
}
#[derive(Resource)]
struct ThemeFonts {
    bold: Handle<Font>,
    mono: Handle<Font>,
}
fn load_fonts(mut commands: Commands, mut fonts: ResMut<Assets<Font>>) {
    let load = |bytes: &[u8]| Font::from_bytes(bytes.to_vec());
    commands.insert_resource(ThemeFonts {
        bold: fonts.add(load(include_bytes!("../../assets/fonts/FiraSans-Bold.ttf"))),
        mono: fonts.add(load(include_bytes!(
            "../../assets/fonts/FiraMono-Medium.ttf"
        ))),
    });
}
fn apply_fonts(
    fonts: Res<ThemeFonts>,
    mut texts: Query<(&TypeRole, &mut TextFont), Added<TypeRole>>,
) {
    for (role, mut text) in &mut texts {
        let handle = match role {
            TypeRole::Display | TypeRole::Heading => &fonts.bold,
            TypeRole::Metric | TypeRole::Overline => &fonts.mono,
            _ => continue,
        };
        *text = text.clone().with_font(handle.clone());
    }
}
pub fn label(parent: &mut ChildSpawnerCommands, text: impl Into<String>, role: TypeRole) {
    label_color(parent, text, role, role.color());
}
pub fn label_color(
    parent: &mut ChildSpawnerCommands,
    text: impl Into<String>,
    role: TypeRole,
    color: Color,
) {
    parent.spawn((
        Text::new(text),
        TextFont::from_font_size(role.size()),
        TextColor(color),
        role,
        Pickable::IGNORE,
    ));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    Quiet,
    Danger,
    Selected,
}
#[derive(Component, Clone, Copy, Debug)]
pub struct StyledButton(pub ButtonStyle);
#[derive(Component, Default, Clone, Copy, Debug)]
pub struct StyledField {
    pub invalid: bool,
}
#[derive(Component)]
pub struct ButtonCaption;

#[derive(Clone, Copy, Debug, PartialEq)]
struct Paint {
    fill: Color,
    border: Color,
    ink: Color,
}
fn paint(style: ButtonStyle, hovered: bool, focused: bool, pressed: bool, disabled: bool) -> Paint {
    if disabled {
        return Paint {
            fill: DISABLED_FILL,
            border: if focused {
                WARM
            } else {
                Color::srgb(0.20, 0.27, 0.31)
            },
            ink: DISABLED_INK,
        };
    }
    let (fill, border, ink) = match style {
        ButtonStyle::Primary => (WARM, WARM, DARK_INK),
        ButtonStyle::Secondary => (FILL, LINE, INK),
        ButtonStyle::Quiet => (SURFACE, LINE, MUTED),
        ButtonStyle::Danger => (Color::srgb(0.23, 0.10, 0.10), DANGER, INK),
        ButtonStyle::Selected => (Color::srgb(0.10, 0.27, 0.31), ICE, INK),
    };
    let fill = if pressed {
        Color::srgb(0.68, 0.40, 0.18)
    } else if hovered && style == ButtonStyle::Primary {
        Color::srgb(1.0, 0.78, 0.48)
    } else if hovered {
        Color::srgb(0.18, 0.35, 0.40)
    } else {
        fill
    };
    Paint {
        fill,
        // Focus is deliberately never hidden by hover. Primary has an ice
        // ring because its idle surface already uses amber.
        border: if focused {
            if style == ButtonStyle::Primary {
                INK
            } else {
                WARM
            }
        } else if hovered {
            ICE
        } else {
            border
        },
        ink: if pressed { INK } else { ink },
    }
}
/// Inhalt/Border/Hitbox sind eine eigene Gestaltung, Button selbst ist Bevy-
/// Eingabe-/Accessibility-Backbone (kein Standard-Feathers-Look).
pub fn button_node(
    style: ButtonStyle,
) -> (Node, BackgroundColor, BorderColor, StyledButton, Hovered) {
    let p = paint(style, false, false, false, false);
    (
        Node {
            min_height: px(42.),
            min_width: px(44.),
            max_width: percent(100.),
            padding: UiRect::axes(px(14.), px(8.)),
            border: UiRect::all(px(2.)),
            border_radius: BorderRadius::px(4., 4., 4., 4.),
            column_gap: px(12.),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            flex_shrink: 1.,
            ..default()
        },
        BackgroundColor(p.fill),
        BorderColor::all(p.border),
        StyledButton(style),
        Hovered::default(),
    )
}
/// Short native action labels stay on one line. The final screenshots exposed
/// Taffy's min-content sizing in a flex row even when the button itself was
/// almost 500px wide. Long German labels retain wrapping instead of clipping.
pub fn button_caption_layout(text: &str) -> TextLayout {
    if text.chars().count() <= 27 {
        TextLayout::no_wrap()
    } else {
        TextLayout::default()
    }
}
pub fn button_caption_node() -> Node {
    Node {
        min_width: px(0.),
        flex_grow: 1.,
        flex_basis: Val::Auto,
        ..default()
    }
}
pub fn button_content(
    parent: &mut ChildSpawnerCommands,
    text: impl Into<String>,
    glyph: Option<&str>,
    style: ButtonStyle,
) {
    let p = paint(style, false, false, false, false);
    let text = text.into();
    let layout = button_caption_layout(&text);
    parent.spawn((
        Text::new(text),
        layout,
        TextFont::from_font_size(17.),
        TextColor(p.ink),
        TypeRole::Body,
        ButtonCaption,
        Pickable::IGNORE,
        button_caption_node(),
    ));
    if let Some(glyph) = glyph {
        parent.spawn((
            Text::new(glyph),
            TextLayout::no_wrap(),
            TextFont::from_font_size(18.),
            TextColor(p.ink),
            TypeRole::Overline,
            ButtonCaption,
            Pickable::IGNORE,
            Node {
                flex_shrink: 0.,
                ..default()
            },
        ));
    }
}
pub fn field_node(width: Val) -> (Node, BackgroundColor, BorderColor, StyledField, Hovered) {
    (
        Node {
            width,
            min_width: px(0.),
            max_width: percent(100.),
            min_height: px(40.),
            padding: px(9.).all(),
            overflow: Overflow::clip_x(),
            border: UiRect::all(px(2.)),
            border_radius: BorderRadius::px(3., 3., 3., 3.),
            ..default()
        },
        BackgroundColor(FIELD_FILL),
        BorderColor::all(LINE),
        StyledField::default(),
        Hovered::default(),
    )
}
pub fn row_node() -> Node {
    Node {
        width: percent(100.),
        column_gap: px(10.),
        row_gap: px(8.),
        flex_wrap: FlexWrap::Wrap,
        align_items: AlignItems::Center,
        ..default()
    }
}
pub fn surface_node() -> (Node, BackgroundColor, BorderColor) {
    (
        Node {
            width: px(1120.),
            max_width: percent(96.),
            max_height: percent(94.),
            overflow: Overflow::scroll_y(),
            padding: px(24.).all(),
            flex_direction: FlexDirection::Column,
            flex_shrink: 1.,
            row_gap: px(14.),
            border: UiRect::all(px(1.)),
            border_radius: BorderRadius::px(8., 8., 8., 8.),
            ..default()
        },
        BackgroundColor(SURFACE),
        BorderColor::all(LINE),
    )
}
pub fn section_node() -> (Node, BackgroundColor, BorderColor) {
    (
        Node {
            width: percent(100.),
            min_width: px(0.),
            padding: px(16.).all(),
            row_gap: px(9.),
            flex_direction: FlexDirection::Column,
            border: UiRect::all(px(1.)),
            border_radius: BorderRadius::px(5., 5., 5., 5.),
            ..default()
        },
        BackgroundColor(CARD),
        BorderColor::all(LINE),
    )
}
pub fn status(
    parent: &mut ChildSpawnerCommands,
    title: &str,
    detail: impl Into<String>,
    error: bool,
) {
    let accent = if error { DANGER } else { ICE };
    parent
        .spawn((
            Node {
                width: percent(100.),
                padding: px(10.).all(),
                flex_direction: FlexDirection::Column,
                row_gap: px(3.),
                border: UiRect {
                    left: px(3.),
                    ..default()
                },
                ..default()
            },
            BackgroundColor(if error {
                Color::srgb(0.20, 0.10, 0.11)
            } else {
                CARD
            }),
            BorderColor::all(accent),
        ))
        .with_children(|s| {
            label_color(s, title, TypeRole::Overline, accent);
            label(s, detail, TypeRole::Body);
        });
}

/// Animation is attached only upon a screen transition; editing values and
/// adjusting scroll keep the same visual positions. Reduced motion is strict.
#[derive(Component)]
pub struct Entrance {
    delay_s: f32,
    elapsed_s: f32,
}
impl Entrance {
    pub fn new(stage: u8) -> Self {
        Self {
            delay_s: (stage.min(5) as f32) * 0.065,
            elapsed_s: 0.,
        }
    }
}
fn entrance_offset(elapsed: f32, delay: f32, reduced: bool) -> f32 {
    if reduced {
        return 0.;
    }
    let t = ((elapsed - delay) / 0.24).clamp(0., 1.);
    12. * (1. - t).powi(3)
}
fn animate_entrance(
    time: Res<Time>,
    prefs: Res<Preferences>,
    mut groups: Query<(&mut Entrance, &mut UiTransform)>,
) {
    for (mut entrance, mut transform) in &mut groups {
        entrance.elapsed_s += time.delta_secs();
        let offset = entrance_offset(entrance.elapsed_s, entrance.delay_s, prefs.reduced_motion);
        transform.set_if_neq(UiTransform::from_xy(px(0.), px(offset)));
    }
}
fn style_controls(
    focus: Res<InputFocus>,
    prefs: Res<Preferences>,
    mut buttons: Query<
        (
            Entity,
            &StyledButton,
            &Hovered,
            Has<Pressed>,
            Has<InteractionDisabled>,
            &mut BackgroundColor,
            &mut BorderColor,
            &mut UiTransform,
            &Children,
        ),
        Without<StyledField>,
    >,
    mut fields: Query<
        (
            Entity,
            &StyledField,
            &Hovered,
            &mut BorderColor,
            &mut BackgroundColor,
        ),
        Without<StyledButton>,
    >,
    mut captions: Query<&mut TextColor, With<ButtonCaption>>,
) {
    for (
        entity,
        style,
        hovered,
        pressed,
        disabled,
        mut fill,
        mut border,
        mut transform,
        children,
    ) in &mut buttons
    {
        let p = paint(
            style.0,
            hovered.get(),
            focus.get() == Some(entity),
            pressed,
            disabled,
        );
        fill.set_if_neq(BackgroundColor(p.fill));
        border.set_if_neq(BorderColor::all(p.border));
        transform.set_if_neq(UiTransform::from_scale(Vec2::splat(
            if pressed && !disabled && !prefs.reduced_motion {
                0.98
            } else {
                1.
            },
        )));
        for child in children.iter() {
            if let Ok(mut color) = captions.get_mut(child) {
                color.set_if_neq(TextColor(p.ink));
            }
        }
    }
    for (entity, field, hovered, mut border, mut fill) in &mut fields {
        let focused = focus.get() == Some(entity);
        border.set_if_neq(BorderColor::all(if field.invalid {
            DANGER
        } else if focused {
            WARM
        } else if hovered.get() {
            ICE
        } else {
            LINE
        }));
        fill.set_if_neq(BackgroundColor(if field.invalid {
            Color::srgb(0.19, 0.08, 0.09)
        } else {
            FIELD_FILL
        }));
    }
}
pub struct ThemePlugin;
impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, load_fonts).add_systems(
            PostUpdate,
            (apply_fonts, animate_entrance, style_controls).before(UiSystems::Prepare),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fokus_bleibt_auch_beim_hover_und_disabled_ist_eindeutig() {
        let focused = paint(ButtonStyle::Primary, true, true, false, false);
        assert_eq!(focused.border, INK);
        let idle = paint(ButtonStyle::Secondary, false, false, false, false);
        let selected = paint(ButtonStyle::Selected, false, false, false, false);
        assert_ne!(idle.border, selected.border);
        let disabled = paint(ButtonStyle::Primary, true, true, true, true);
        let idle_disabled = paint(ButtonStyle::Secondary, false, false, false, true);
        assert_eq!(disabled.fill, idle_disabled.fill);
        assert_eq!(disabled.ink, idle_disabled.ink);
        assert_eq!(disabled.border, WARM);
    }
    #[test]
    fn kurze_aktionsbeschriftungen_nutzen_die_breite() {
        for name in [
            "Solo spielen",
            "Runde hosten",
            "Einladung einlösen",
            "Einstellungen",
            "Beitreten",
        ] {
            assert_eq!(
                button_caption_layout(name).linebreak,
                TextLayout::no_wrap().linebreak
            );
        }
        assert_eq!(
            button_caption_layout("Eine sehr lange deutsche Aktionsbeschriftung zum Testen")
                .linebreak,
            TextLayout::default().linebreak
        );
        assert_eq!(button_caption_node().flex_grow, 1.);
    }
    #[test]
    fn bewegungsreduktion_und_staffelung() {
        assert_eq!(entrance_offset(0., 0.3, true), 0.);
        assert!(entrance_offset(0.15, 0., false) < entrance_offset(0.15, 0.2, false));
        assert_eq!(entrance_offset(0.75, 0.2, false), 0.);
    }
}
