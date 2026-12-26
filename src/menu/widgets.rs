//! Lunex-Geometrie und gemeinsame UI-Signale. Der Eingabefokus bleibt nativ.
use crate::preferences::Preferences;
use bevy::{
    input_focus::InputFocus, prelude::*, ui::UiSystems as BevyUiSystems,
    ui_widgets::ScrollIntoView, window::PrimaryWindow,
};
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiSystems};

pub const PANEL: Color = super::theme::SURFACE;
pub const ICE: Color = super::theme::ICE;
pub const WARM: Color = super::theme::WARM;
pub const BUTTON: Color = Color::srgb(0.12, 0.23, 0.30);
pub const FOCUS: Color = Color::srgb(0.56, 0.35, 0.12);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiSignal {
    Focus,
    Activate,
    Back,
    Reject,
    Purchase,
    ConnectionError,
}
#[derive(Resource, Default)]
pub struct UiSignals(pub Vec<UiSignal>);
impl UiSignals {
    pub fn emit(&mut self, signal: UiSignal) {
        if self.0.len() < 64 {
            self.0.push(signal);
        }
    }
}
#[derive(Component, Clone, Debug)]
pub struct WidgetKey(pub String);
#[derive(Component)]
struct LayoutViewport;
#[derive(Component)]
struct LayoutShell;
#[derive(Component)]
struct LayoutInner;
/// Zwei gleich breite, responsiv umbrechende Karten im Lunex-Innenraster.
#[derive(Component, Clone, Copy, Debug)]
pub struct ResponsiveGroup {
    pub min_column_width: f32,
}
impl Default for ResponsiveGroup {
    fn default() -> Self {
        Self {
            min_column_width: 360.,
        }
    }
}
impl ResponsiveGroup {
    pub fn node() -> Node {
        Node {
            display: Display::Grid,
            width: percent(100.),
            row_gap: px(12.),
            column_gap: px(12.),
            grid_template_columns: vec![GridTrack::flex(1.)],
            ..default()
        }
    }
}
const SHELL_MAX_W: f32 = 1120.;
const OUTER_GUTTER: f32 = 14.;
const INNER_GUTTER: f32 = 25.;
/// Dieses native Panel nimmt die von Lunex berechnete max. Größe an.
#[derive(Component)]
pub struct ShellPanel;
pub struct WidgetsPlugin;
impl Plugin for WidgetsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiSignals>()
            .add_systems(Startup, layout_tree)
            .add_systems(Update, update_viewport)
            .add_systems(
                PostUpdate,
                (apply_shell, apply_groups).after(UiSystems::Compute),
            )
            .add_systems(
                PostUpdate,
                (focus_signal, scroll_focused).after(BevyUiSystems::Layout),
            );
    }
}
fn layout_tree(mut commands: Commands) {
    commands
        .spawn((
            Name::new("Lunex-Viewport · Menü"),
            UiLayoutRoot::new_2d(),
            LayoutViewport,
            Dimension::from((SHELL_MAX_W + 2. * OUTER_GUTTER, 700.)),
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            root.spawn((
                Name::new("Lunex-Menügrenzen"),
                LayoutShell,
                Pickable::IGNORE,
                UiLayout::boundary()
                    .pos1(Ab(OUTER_GUTTER))
                    .pos2(Rl(100.) - Ab(OUTER_GUTTER))
                    .pack(),
            ))
            .with_children(|shell| {
                shell.spawn((
                    Name::new("Lunex-Innenraster / zwei Karten"),
                    LayoutInner,
                    Pickable::IGNORE,
                    UiLayout::boundary()
                        .pos1(Ab(INNER_GUTTER))
                        .pos2(Rl(100.) - Ab(INNER_GUTTER))
                        .pack(),
                ));
            });
        });
}
fn update_viewport(
    window: Query<&Window, With<PrimaryWindow>>,
    prefs: Res<Preferences>,
    mut root: Query<&mut Dimension, With<LayoutViewport>>,
) {
    let (Ok(window), Ok(mut root)) = (window.single(), root.single_mut()) else {
        return;
    };
    let size = Vec2::new(
        (window.width() / prefs.ui_scale).min(SHELL_MAX_W + 2. * OUTER_GUTTER),
        window.height() / prefs.ui_scale,
    );
    if **root != size {
        **root = size;
    }
}
fn apply_shell(
    shell: Query<&Dimension, With<LayoutShell>>,
    mut panels: Query<&mut Node, With<ShellPanel>>,
) {
    let Ok(shell) = shell.single() else { return };
    if shell.x < 250. || shell.y < 250. {
        return;
    }
    for mut node in &mut panels {
        let w = px(shell.x.min(SHELL_MAX_W));
        let h = px(shell.y);
        if node.width != w || node.max_height != h {
            node.width = w;
            node.max_height = h;
        }
    }
}
fn apply_groups(
    inner: Query<&Dimension, With<LayoutInner>>,
    mut groups: Query<(&ResponsiveGroup, &mut Node)>,
) {
    let Ok(inner) = inner.single() else {
        return;
    };
    for (group, mut node) in &mut groups {
        let columns = if inner.x >= group.min_column_width * 2. + 12. {
            2
        } else {
            1
        };
        let tracks = vec![GridTrack::flex(1.); columns];
        if node.grid_template_columns != tracks {
            node.grid_template_columns = tracks;
        }
    }
}
/// Tab-Navigation muss auch bei hoher UI-Skalierung und langen deutschen
/// Beschriftungen erreichbar bleiben. Erst nach echter Bevy-Layoutberechnung
/// scrollen; ein ruhender Fokus erzwingt nicht die Scrollposition.
fn scroll_focused(
    mut commands: Commands,
    focus: Option<Res<InputFocus>>,
    keys: Query<&ComputedNode, With<WidgetKey>>,
    mut last: Local<Option<Entity>>,
) {
    let target = focus.and_then(|f| f.get());
    if *last == target {
        return;
    }
    if let Some(target) = target {
        if let Ok(node) = keys.get(target) {
            if node.size() == Vec2::ZERO {
                return;
            }
            commands.trigger(ScrollIntoView { entity: target });
        }
    }
    *last = target;
}
fn focus_signal(
    focus: Option<Res<InputFocus>>,
    keys: Query<&WidgetKey>,
    mut old: Local<Option<String>>,
    mut signals: ResMut<UiSignals>,
) {
    let current = focus
        .and_then(|f| f.get())
        .and_then(|e| keys.get(e).ok())
        .map(|k| k.0.clone());
    if *old != current {
        if current.is_some() {
            signals.emit(UiSignal::Focus);
        }
        *old = current;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input_focus::FocusCause;
    #[test]
    fn lunex_berechnet_zwei_bildschirmformate_und_umbruch() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>()
            .add_systems(Startup, layout_tree)
            .add_systems(
                Update,
                (bevy_lunex::system_layout_compute, apply_shell, apply_groups).chain(),
            );
        let panel = app.world_mut().spawn((ShellPanel, Node::default())).id();
        let group = app
            .world_mut()
            .spawn((ResponsiveGroup::default(), ResponsiveGroup::node()))
            .id();
        app.update();
        let root = app
            .world_mut()
            .query_filtered::<Entity, With<LayoutViewport>>()
            .single(app.world())
            .unwrap();
        for (size, width, height, cols) in [
            (Vec2::new(1148., 720.), 1120., 692., 2),
            (Vec2::new(1148., 1080.), 1120., 1052., 2),
            (Vec2::new(720., 600.), 692., 572., 1),
        ] {
            **app.world_mut().get_mut::<Dimension>(root).unwrap() = size;
            app.update();
            let node = app.world().get::<Node>(panel).unwrap();
            assert_eq!(node.width, px(width));
            assert_eq!(node.max_height, px(height));
            assert_eq!(
                app.world()
                    .get::<Node>(group)
                    .unwrap()
                    .grid_template_columns
                    .len(),
                cols
            );
        }
    }
    #[test]
    fn logischer_fokuswechsel_nur_ein_signal() {
        let mut app = App::new();
        app.init_resource::<InputFocus>()
            .init_resource::<UiSignals>()
            .add_systems(Update, focus_signal);
        let a = app.world_mut().spawn(WidgetKey("solo".into())).id();
        let b = app.world_mut().spawn(WidgetKey("host".into())).id();
        let same_a = app.world_mut().spawn(WidgetKey("solo".into())).id();
        for entity in [a, same_a, b, b] {
            app.world_mut()
                .resource_mut::<InputFocus>()
                .set(entity, FocusCause::Navigated);
            app.update();
        }
        assert_eq!(
            app.world().resource::<UiSignals>().0,
            [UiSignal::Focus, UiSignal::Focus]
        );
    }
}
