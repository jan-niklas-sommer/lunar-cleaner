//! Lunex-Geometrie und gemeinsame UI-Signale. Der Eingabefokus bleibt nativ.
use crate::preferences::Preferences;
use bevy::{input_focus::InputFocus, prelude::*, window::PrimaryWindow};
use bevy_lunex::prelude::{Ab, Dimension, Rl, UiLayout, UiLayoutRoot, UiSystems};

pub const PANEL: Color = Color::srgba(0.035, 0.075, 0.12, 0.96);
pub const ICE: Color = Color::srgb(0.45, 0.83, 0.97);
pub const WARM: Color = Color::srgb(0.95, 0.63, 0.29);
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
/// Dieses native Panel nimmt die von Lunex berechnete max. Größe an.
#[derive(Component)]
pub struct ShellPanel;
pub struct WidgetsPlugin;
impl Plugin for WidgetsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UiSignals>()
            .add_systems(Startup, layout_tree)
            .add_systems(Update, (update_viewport, focus_signal))
            .add_systems(PostUpdate, apply_shell.after(UiSystems::Compute));
    }
}
fn layout_tree(mut commands: Commands) {
    commands
        .spawn((
            Name::new("Lunex-Viewport · Menü"),
            UiLayoutRoot::new_2d(),
            LayoutViewport,
            Dimension::from((900., 700.)),
            Pickable::IGNORE,
        ))
        .with_children(|root| {
            root.spawn((
                Name::new("Lunex-Menügrenzen"),
                LayoutShell,
                Pickable::IGNORE,
                UiLayout::boundary()
                    .pos1(Ab(14.))
                    .pos2(Rl(100.) - Ab(14.))
                    .pack(),
            ));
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
        (window.width() / prefs.ui_scale).min(940.),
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
        let w = px(shell.x.min(860.));
        let h = px(shell.y);
        if node.width != w || node.max_height != h {
            node.width = w;
            node.max_height = h;
        }
    }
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
    if let Some(key) = current {
        if old.as_ref() != Some(&key) {
            signals.emit(UiSignal::Focus);
            *old = Some(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input_focus::FocusCause;
    #[test]
    fn lunex_berechnet_zwei_bildschirmformate() {
        let mut app = App::new();
        app.init_resource::<Assets<Image>>().add_systems(
            Update,
            (bevy_lunex::system_layout_compute, apply_shell).chain(),
        );
        let root = app
            .world_mut()
            .spawn((UiLayoutRoot::new_2d(), Dimension::from((940., 720.))))
            .id();
        let geometry = app
            .world_mut()
            .spawn((
                ChildOf(root),
                LayoutShell,
                UiLayout::boundary()
                    .pos1(Ab(14.))
                    .pos2(Rl(100.) - Ab(14.))
                    .pack(),
            ))
            .id();
        let native = app.world_mut().spawn((ShellPanel, Node::default())).id();
        app.update();
        assert_eq!(
            **app.world().get::<Dimension>(geometry).unwrap(),
            Vec2::new(912., 692.)
        );
        assert_eq!(
            app.world().get::<Node>(native).unwrap().max_height,
            px(692.)
        );
        **app.world_mut().get_mut::<Dimension>(root).unwrap() = Vec2::new(940., 1440.);
        app.update();
        assert_eq!(app.world().get::<Node>(native).unwrap().width, px(860.));
        assert_eq!(
            app.world().get::<Node>(native).unwrap().max_height,
            px(1412.)
        );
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
