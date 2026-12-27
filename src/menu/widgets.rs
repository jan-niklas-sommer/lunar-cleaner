//! Lunex-Geometrie und gemeinsame UI-Signale. Der Eingabefokus bleibt nativ.
use crate::preferences::Preferences;
use bevy::{
    input_focus::{
        AcquireFocus, FocusCause, FocusGained, InputFocus, InputFocusSystems,
        tab_navigation::{NavAction, TabGroup, TabNavigation},
    },
    prelude::*,
    ui::{InteractionDisabled, UiSystems as BevyUiSystems},
    ui_widgets::ScrollIntoView,
    window::PrimaryWindow,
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

/// Last *logical* widget, not just its entity: rebuilding a panel can recreate
/// a button with the same key. That must not play another focus cue.
#[derive(Resource, Default)]
struct LastWidgetFocus(Option<(Entity, String)>);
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
            .init_resource::<LastWidgetFocus>()
            .add_observer(focus_signal)
            .add_observer(keep_modal_focus)
            .add_systems(Startup, layout_tree)
            .add_systems(Update, update_viewport)
            .add_systems(
                PostUpdate,
                (apply_shell, apply_groups).after(UiSystems::Compute),
            )
            .add_systems(
                PostUpdate,
                recover_disabled_focus.before(InputFocusSystems::FocusChangeEvents),
            )
            .add_systems(
                PostUpdate,
                show_invalid_field_focus
                    .after(recover_disabled_focus)
                    .before(BevyUiSystems::Prepare),
            )
            .add_systems(
                PostUpdate,
                forget_cleared_focus.after(InputFocusSystems::FocusChangeEvents),
            )
            .add_systems(
                PostUpdate,
                scroll_focused
                    .after(recover_disabled_focus)
                    .after(BevyUiSystems::Layout),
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
    keys: Query<&ComputedNode, (With<WidgetKey>, Without<InteractionDisabled>)>,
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
/// An enabled button/field already claims AcquireFocus before it reaches its
/// group. Clicking the padding or a disabled action must not bubble to the
/// Window and clear focus: after that, native Tab only searches non-modal groups.
fn keep_modal_focus(mut event: On<AcquireFocus>, groups: Query<&TabGroup>) {
    if groups.get(event.focused_entity).is_ok_and(|g| g.modal) {
        event.propagate(false);
    }
}

/// The theme deliberately keeps the red error border on invalid fields.
/// Render a separate warm focus ring, so invalid input never hides the
/// keyboard target. Native cursor, validation and input events remain intact.
/// Clear the ring in-place rather than repeatedly changing archetypes.
fn show_invalid_field_focus(
    mut commands: Commands,
    focus: Option<Res<InputFocus>>,
    mut fields: Query<
        (
            Entity,
            &super::theme::StyledField,
            Has<InteractionDisabled>,
            Option<&mut Outline>,
        ),
        With<WidgetKey>,
    >,
) {
    let target = focus.and_then(|f| f.get());
    for (entity, field, disabled, existing) in &mut fields {
        let focused_invalid = field.invalid && !disabled && target == Some(entity);
        let ring = Outline::new(
            px(2.),
            px(1.),
            if focused_invalid { WARM } else { Color::NONE },
        );
        if let Some(mut existing) = existing {
            existing.set_if_neq(ring);
        } else if focused_invalid {
            commands.entity(entity).insert(ring);
        }
    }
}

/// Native buttons/fields already reject disabled activation. When validation
/// disables the *focused* action, keep Tab inside the same modal instead of
/// stranding focus on a now-inactive button or focusing a background dialog.
fn recover_disabled_focus(
    focus: Option<ResMut<InputFocus>>,
    disabled: Query<(), (With<WidgetKey>, With<InteractionDisabled>)>,
    all_disabled: Query<(), With<InteractionDisabled>>,
    parents: Query<&ChildOf>,
    groups: Query<&TabGroup>,
    navigation: TabNavigation,
) {
    let Some(mut focus) = focus else { return };
    let Some(entity) = focus.get().filter(|e| disabled.contains(*e)) else {
        return;
    };
    let first = parents
        .iter_ancestors(entity)
        .find(|e| groups.get(*e).is_ok_and(|g| g.modal))
        .and_then(|root| navigation.initialize(root, NavAction::First).ok())
        .filter(|candidate| !all_disabled.contains(*candidate));
    if let Some(first) = first {
        focus.set(first, FocusCause::Navigated);
    } else {
        focus.clear();
    }
}

/// Bevy dispatches the full FIFO of focus acquisitions (mouse, keyboard, or
/// programmatic restore). Sampling only InputFocus::get once per frame loses
/// e.g. A -> B -> A. Ignore bubbling copies but preserve the event for parents.
fn focus_signal(
    event: On<FocusGained>,
    keys: Query<&WidgetKey, Without<InteractionDisabled>>,
    mut old: ResMut<LastWidgetFocus>,
    mut signals: ResMut<UiSignals>,
) {
    let entity = event.original_event_target();
    if entity != event.entity {
        return;
    }
    let Ok(key) = keys.get(entity) else {
        old.0 = None;
        return;
    };
    // Two distinct entities with the same stable key mean a UI rebuild.
    // The exact same entity gaining focus anew means it actually lost focus
    // (Bevy doesn't emit FocusGained for duplicate set calls).
    if !old
        .0
        .as_ref()
        .is_some_and(|(previous, name)| *previous != entity && name == &key.0)
    {
        signals.emit(UiSignal::Focus);
    }
    old.0 = Some((entity, key.0.clone()));
}

fn forget_cleared_focus(focus: Option<Res<InputFocus>>, mut old: ResMut<LastWidgetFocus>) {
    if focus.and_then(|f| f.get()).is_none() {
        old.0 = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input_focus::{process_recorded_focus_changes, tab_navigation::TabIndex};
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
        install_focus_test(&mut app);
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

    fn install_focus_test(app: &mut App) {
        app.init_resource::<InputFocus>()
            .init_resource::<LastWidgetFocus>()
            .init_resource::<UiSignals>()
            .add_observer(focus_signal)
            .add_systems(
                Update,
                (
                    recover_disabled_focus,
                    process_recorded_focus_changes,
                    forget_cleared_focus,
                )
                    .chain(),
            );
    }

    #[test]
    fn schnelle_fokusfolge_zaehlt_jeden_wechsel_ab_bis_a_ohne_bubbling_duplikate() {
        let mut app = App::new();
        install_focus_test(&mut app);
        let parent = app.world_mut().spawn_empty().id();
        let a = app
            .world_mut()
            .spawn((WidgetKey("address".into()), ChildOf(parent)))
            .id();
        let b = app
            .world_mut()
            .spawn((WidgetKey("back".into()), ChildOf(parent)))
            .id();
        for entity in [a, b, a, a] {
            app.world_mut()
                .resource_mut::<InputFocus>()
                .set(entity, FocusCause::Navigated);
        }
        app.update();
        assert_eq!(app.world().resource::<UiSignals>().0, [UiSignal::Focus; 3]);
        app.world_mut().resource_mut::<InputFocus>().clear();
        app.update();
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(a, FocusCause::Navigated);
        app.update();
        assert_eq!(app.world().resource::<UiSignals>().0.len(), 4);
    }

    #[test]
    fn deaktivierter_fokus_bleibt_im_eigenen_dialog_und_meldet_nur_ersatz() {
        let mut app = App::new();
        install_focus_test(&mut app);
        let world = app.world_mut();
        let bg = world.spawn(TabGroup::modal()).id();
        world.spawn((ChildOf(bg), WidgetKey("hidden-back".into()), TabIndex(0)));
        let dialog = world.spawn(TabGroup::modal()).id();
        let submit = world
            .spawn((ChildOf(dialog), WidgetKey("submit".into()), TabIndex(0)))
            .id();
        let back = world
            .spawn((ChildOf(dialog), WidgetKey("back".into()), TabIndex(1)))
            .id();
        world
            .resource_mut::<InputFocus>()
            .set(submit, FocusCause::Navigated);
        app.update();
        app.world_mut().resource_mut::<UiSignals>().0.clear();
        app.world_mut()
            .entity_mut(submit)
            .insert(InteractionDisabled)
            .remove::<TabIndex>();
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(back));
        assert_eq!(app.world().resource::<UiSignals>().0, [UiSignal::Focus]);
        app.world_mut()
            .entity_mut(back)
            .insert(InteractionDisabled)
            .remove::<TabIndex>();
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), None);
        assert_eq!(app.world().resource::<UiSignals>().0, [UiSignal::Focus]);
    }

    #[test]
    fn klick_auf_deaktiviert_oder_dialogrand_verliert_den_tabpfad_nicht() {
        use bevy::input_focus::{
            on_window_acquire_focus_clear, tab_navigation::acquire_focus_tab_index,
        };
        let mut app = App::new();
        install_focus_test(&mut app);
        app.add_observer(acquire_focus_tab_index)
            .add_observer(keep_modal_focus)
            .add_observer(on_window_acquire_focus_clear);
        let world = app.world_mut();
        let window = world.spawn(Window::default()).id();
        let dialog = world.spawn(TabGroup::modal()).id();
        let field = world
            .spawn((ChildOf(dialog), WidgetKey("field".into()), TabIndex(0)))
            .id();
        let back = world
            .spawn((ChildOf(dialog), WidgetKey("back".into()), TabIndex(1)))
            .id();
        let off = world.spawn((ChildOf(dialog), InteractionDisabled)).id();
        let caption = world.spawn(ChildOf(off)).id();
        for (target, wanted) in [
            (field, field),
            (caption, field),
            (dialog, field),
            (back, back),
        ] {
            world.trigger(AcquireFocus {
                focused_entity: target,
                window,
            });
            assert_eq!(world.resource::<InputFocus>().get(), Some(wanted));
        }
        // Outside a modal the engine's normal click-away behavior remains intact.
        let outside = world.spawn_empty().id();
        world.trigger(AcquireFocus {
            focused_entity: outside,
            window,
        });
        assert_eq!(world.resource::<InputFocus>().get(), None);
        app.update();
        assert_eq!(app.world().resource::<UiSignals>().0, [UiSignal::Focus; 2]);
    }

    #[test]
    fn ungueltiges_eingabefeld_behaelt_fehlerfarbe_und_eigenen_fokusring() {
        let mut app = App::new();
        app.init_resource::<InputFocus>()
            .add_systems(Update, show_invalid_field_focus);
        let address = app
            .world_mut()
            .spawn((
                WidgetKey("address".into()),
                super::super::theme::StyledField { invalid: true },
                BorderColor::all(super::super::theme::DANGER),
            ))
            .id();
        let other = app.world_mut().spawn(WidgetKey("back".into())).id();
        for (target, invalid, expected) in [
            (address, true, WARM),
            (other, true, Color::NONE),
            (address, false, Color::NONE),
            (address, true, WARM),
        ] {
            let world = app.world_mut();
            world
                .resource_mut::<InputFocus>()
                .set(target, FocusCause::Navigated);
            world
                .get_mut::<super::super::theme::StyledField>(address)
                .unwrap()
                .invalid = invalid;
            app.update();
            let ring = app.world().get::<Outline>(address).unwrap();
            assert_eq!(ring.color, expected);
            assert_eq!(ring.width, px(2.));
            assert_eq!(ring.offset, px(1.));
            assert_eq!(
                *app.world().get::<BorderColor>(address).unwrap(),
                BorderColor::all(super::super::theme::DANGER)
            );
        }
        app.world_mut()
            .entity_mut(address)
            .insert(InteractionDisabled);
        app.update();
        assert_eq!(
            app.world().get::<Outline>(address).unwrap().color,
            Color::NONE
        );
    }
}
