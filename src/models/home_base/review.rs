//! Opt-in station camera flight for the existing native screenshot harness.
use crate::{
    balancing::Balancing,
    models::home_base::preview_base,
    planet::grid::PlanetGrid,
    session::GameState,
    world_origin::{MainCamera, WorldOrigin, render_translation},
};
use bevy::{math::DVec3, prelude::*};

pub(super) fn orbit(
    time: Res<Time<Real>>,
    state: Res<State<GameState>>,
    values: Res<Balancing>,
    grid: Option<Res<PlanetGrid>>,
    origin: Res<WorldOrigin>,
    mut elapsed: Local<f32>,
    mut cams: Query<&mut Transform, With<MainCamera>>,
) {
    if *state.get() != GameState::Menu
        || std::env::var_os("EISPLANET_REVIEW_PNG").is_none()
        || std::env::var("EISPLANET_REVIEW_CASE").as_deref() != Ok("station:flight")
    {
        return;
    }
    let (Some(grid), Ok(mut cam)) = (grid, cams.single_mut()) else {
        return;
    };
    let base = preview_base(&grid, &values.homebase);
    let c = base.workbench_center();
    let h = base.spec.deck_height_m;
    *elapsed += time.delta_secs().min(0.1);
    let t = ((*elapsed - 0.7) / 3.6).clamp(0., 1.);
    let smooth = (t * t * (3. - 2. * t)) as f64;
    let a = DVec3::new(
        base.deck_half_width() - 0.55,
        h + 1.22,
        -base.deck_half_length() + 0.9,
    );
    let b = DVec3::new(c.x + 1.0, h + 1.35, c.y - 2.25);
    let at = base.point(a.lerp(b, smooth));
    let target = base.point(
        DVec3::new(-2.2, h + 0.42, base.deck_half_length() - 1.6)
            .lerp(DVec3::new(c.x + 0.65, h + 0.55, c.y - 0.18), smooth),
    );
    cam.set_if_neq(
        Transform::from_translation(render_translation(at, origin.0))
            .looking_to((target - at).normalize().as_vec3(), base.anchor.as_vec3()),
    );
}

use crate::{
    game::home_base::HomeBase,
    menu::widgets::WidgetKey,
    session::{LocalPlayer, Players},
};
use bevy::{
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
        mouse::MouseMotion,
    },
    input_focus::{FocusCause, InputFocus},
    window::PrimaryWindow,
};

#[derive(Default)]
pub(super) struct Approach {
    frames: u32,
    phase: u8,
    menu_pressed: bool,
    menu_last: Option<&'static str>,
}
/// Native Solo action, A/S walking and mouse turning only. No teleported
/// player or fabricated door state. This runs only for the explicit native QA.
pub(super) fn native_approach(
    state: Res<State<GameState>>,
    base: Option<Res<HomeBase>>,
    players: Option<Res<Players>>,
    local: Option<Res<LocalPlayer>>,
    widgets: Query<(Entity, &WidgetKey)>,
    window: Query<Entity, With<PrimaryWindow>>,
    mut focus: ResMut<InputFocus>,
    mut keys: MessageWriter<KeyboardInput>,
    mut motion: MessageWriter<MouseMotion>,
    mut route: Local<Approach>,
) {
    if std::env::var("EISPLANET_REVIEW_CASE").as_deref() != Ok("station:play")
        || std::env::var_os("EISPLANET_REVIEW_PNG").is_none()
    {
        return;
    }
    route.frames += 1;
    let Ok(window) = window.single() else {
        return;
    };
    let mut key = |key_code, logical_key, state| {
        keys.write(KeyboardInput {
            key_code,
            logical_key,
            state,
            text: None,
            repeat: false,
            window,
        });
    };
    if route.menu_pressed {
        key(KeyCode::Enter,Key::Enter,ButtonState::Released);
        route.menu_pressed=false;
    } else if *state.get()==GameState::Menu&&route.frames>=30&&route.frames%8==0 {
        if let Some((entity,next,terminal))=crate::review_ui::next_solo_route(widgets.iter())&&route.menu_last!=Some(next){
            focus.set(entity,FocusCause::Navigated); key(KeyCode::Enter,Key::Enter,ButtonState::Pressed);
            route.menu_pressed=true;route.menu_last=Some(next);
            if terminal{route.phase=2;} // walking starts only in actual Playing below
            info!("REVIEW E153: native menu route {next}");
        }
    }
    if *state.get()==GameState::Menu{return;}
    if *state.get() != GameState::Playing {
        return;
    }
    let (Some(base), Some(players), Some(local)) = (base, players, local) else {
        return;
    };
    let Some(player) = players.get(local.0) else {
        return;
    };
    let q = base.local(player.pose.pos);
    let c = base.workbench_center();
    let x_target = c.x + base.spec.bench_width_m * 0.24 + 1.02;
    let z_target = c.y - base.spec.bench_depth_m * 0.45 - 1.52;
    match route.phase {
        2 => {
            key(
                KeyCode::KeyA,
                Key::Character("a".into()),
                ButtonState::Pressed,
            );
            route.phase = 3;
        }
        3 if q.x <= x_target => {
            key(
                KeyCode::KeyA,
                Key::Character("a".into()),
                ButtonState::Released,
            );
            key(
                KeyCode::KeyS,
                Key::Character("s".into()),
                ButtonState::Pressed,
            );
            route.phase = 4;
        }
        4 if q.z >= z_target => {
            key(
                KeyCode::KeyS,
                Key::Character("s".into()),
                ButtonState::Released,
            );
            // Turn half a revolution towards the cabinet and glance downward.
            motion.write(MouseMotion {
                delta: Vec2::new(2094., 400.),
            });
            info!(
                "REVIEW E153: walked to service bay at local pose {q:?}; door uses real proximity"
            );
            route.phase = 5;
        }
        _ => {}
    }
}
pub(super) fn install(app: &mut App) {
    if std::env::var_os("EISPLANET_REVIEW_PNG").is_some() {
        app.add_systems(
            PostUpdate,
            orbit.before(bevy::transform::TransformSystems::Propagate),
        )
        .add_systems(PreUpdate, native_approach.before(InputSystems));
    }
}
