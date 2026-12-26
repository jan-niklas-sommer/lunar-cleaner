//! E76: menu uses the real station model and one MainCamera. The only preview
//! state prepared here is read-only geometric data, never a game round.
use crate::{
    balancing::Balancing,
    models::home_base::{menu_view, preview_base},
    planet::grid::PlanetGrid,
    preferences::Preferences,
    session::GameState,
    world_origin::{MainCamera, WorldOrigin, render_translation},
};
use bevy::prelude::*;

pub const SUBTITLE: &str = "Aufbrechen. Auftauen. Zusammen.";
pub const OFFLINE: &str =
    "Solo läuft auf diesem Rechner. Für lokale Koop-Tests sind weder Konto noch Tunnel nötig.";

/// The renderer needs a real Grid before the first session; this is pure
/// geometry, not an IceWorld. No RoundSetup, seed, player or payout exists yet.
fn prepare_preview_grid(
    mut commands: Commands,
    values: Res<Balancing>,
    grid: Option<Res<PlanetGrid>>,
) {
    if grid.is_none() {
        commands.insert_resource(PlanetGrid::new(
            values.welt.radius_m as f64,
            values.welt.hex_ziel_m2,
        ));
    }
}
#[derive(Resource, Default)]
struct MenuCameraState {
    preview_visible: bool,
}
#[derive(Component)]
struct EnterFade {
    remaining: f32,
}
const FADE_S: f32 = 0.28;
fn station_camera(
    state: Res<State<GameState>>,
    values: Res<Balancing>,
    grid: Option<Res<PlanetGrid>>,
    origin: Res<WorldOrigin>,
    mut menu: ResMut<MenuCameraState>,
    mut camera: Query<(&mut Transform, &mut Projection), With<MainCamera>>,
) {
    if *state.get() != GameState::Menu {
        return;
    }
    let (Some(grid), Ok((mut camera, mut projection))) = (grid, camera.single_mut()) else {
        return;
    };
    let base = preview_base(&grid, &values.homebase);
    let (eye, target, up) = menu_view(&base);
    let next = Transform::from_translation(render_translation(eye, origin.0))
        .looking_to((target - eye).normalize().as_vec3(), up.as_vec3());
    camera.set_if_neq(next);
    if let Projection::Perspective(lens) = &mut *projection {
        lens.fov = crate::palette::VIEW_FOV_Y_DEG.to_radians();
    }
    menu.preview_visible = true;
}
/// MainCamera hands off to the existing authoritative controller at its real
/// spawn/loaded pose. Only the screen fades, not the avatar or the physics.
fn enter_fade(mut commands: Commands, mut menu: ResMut<MenuCameraState>, prefs: Res<Preferences>) {
    if !std::mem::take(&mut menu.preview_visible) || prefs.reduced_motion {
        return;
    }
    commands.spawn((
        Name::new("Stationsübergang"),
        EnterFade { remaining: FADE_S },
        DespawnOnExit(GameState::Playing),
        Pickable::IGNORE,
        GlobalZIndex(2000),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100.),
            height: percent(100.),
            ..default()
        },
        BackgroundColor(Color::srgba(0.01, 0.02, 0.03, 0.86)),
    ));
}
fn fade(
    time: Res<Time<Real>>,
    prefs: Res<Preferences>,
    mut commands: Commands,
    mut overlay: Query<(Entity, &mut EnterFade, &mut BackgroundColor)>,
) {
    for (entity, mut fade, mut color) in &mut overlay {
        fade.remaining -= time.delta_secs();
        if prefs.reduced_motion || fade.remaining <= 0. {
            commands.entity(entity).despawn();
        } else {
            color.0 = Color::srgba(
                0.01,
                0.02,
                0.03,
                0.86 * (fade.remaining / FADE_S).clamp(0., 1.),
            );
        }
    }
}
pub struct HomeMenuPlugin;
impl Plugin for HomeMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuCameraState>()
            .add_systems(Startup, prepare_preview_grid)
            .add_systems(Update, (station_camera, fade))
            .add_systems(OnEnter(GameState::Playing), enter_fade);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_grid_has_no_round_or_world_mutation() {
        let values = Balancing::load();
        let mut app = App::new();
        app.insert_resource(values)
            .add_systems(Startup, prepare_preview_grid);
        app.update();
        let world = app.world();
        let grid = world.resource::<PlanetGrid>();
        assert_eq!(
            grid.radius(),
            world.resource::<Balancing>().welt.radius_m as f64
        );
        assert!(!world.contains_resource::<crate::planet::ice::IceWorld>());
        assert!(!world.contains_resource::<crate::session::Players>());
        assert!(!world.contains_resource::<crate::session::SnapshotEpoch>());
        let base = preview_base(grid, &world.resource::<Balancing>().homebase);
        let (eye, target, up) = menu_view(&base);
        assert!(eye.is_finite() && target.is_finite() && (eye - target).length() > 1.);
        assert!((up.length() - 1.).abs() < 1e-8);
    }
}
