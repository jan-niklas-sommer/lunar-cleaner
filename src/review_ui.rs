//! Opt-in screenshot and reproducible input acceptance; never active in regular play.
use bevy::{
    app::AppExit,
    input::{ButtonState, InputSystems, keyboard::{Key, KeyboardInput}},
    input_focus::{FocusCause, InputFocus},
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
    window::PrimaryWindow,
};
use crate::menu::widgets::WidgetKey;
use std::{path::PathBuf, time::Instant};

#[derive(Resource)]
struct Capture {
    path: PathBuf,
    frames: u32,
    target_frames: u32,
    requested: bool,
    case: String,
    start: Instant,
    frame_ms: Vec<f64>,
}
pub fn size() -> (u32, u32) {
    let configured = std::env::var("EISPLANET_REVIEW_SIZE").ok();
    configured.as_deref()
        .and_then(|s| s.split_once('x'))
        .and_then(|(w,h)| Some((w.parse::<u32>().ok()?,h.parse::<u32>().ok()?)))
        .filter(|&(w,h)| w>=640 && w<=4000 && h>=480 && h<=2500)
        .unwrap_or((1600,900))
}
pub fn install(app: &mut App) {
    if let Some(path) = std::env::var_os("EISPLANET_REVIEW_PNG").map(PathBuf::from) {
        if path.exists() {
            eprintln!("Review path already exists; no capture");
            return;
        }
        let case = std::env::var("EISPLANET_REVIEW_CASE").unwrap_or_default();
        let target_frames = std::env::var("EISPLANET_REVIEW_FRAMES").ok()
            .and_then(|v| v.parse::<u32>().ok()).unwrap_or(100).clamp(100, 1800);
        app.insert_resource(Capture {path,frames:0,target_frames,requested:false,case,start:Instant::now(),frame_ms:Vec::new()})
            .add_systems(PreUpdate, scripted_input.before(InputSystems))
            .add_systems(Update,capture);
    }
}
/// Synthetic native keyboard messages go through InputSystems, native focus and
/// actual menu validation. An explicit focus setup is not a mouse interaction.
fn scripted_input(
    c: Res<Capture>,
    mut focus: ResMut<InputFocus>,
    widgets: Query<(Entity,&WidgetKey)>,
    window: Query<Entity,With<PrimaryWindow>>,
    mut keys: MessageWriter<KeyboardInput>,
) {
    let Ok(window) = window.single() else { return };
    let mut key = |code: KeyCode, logical: Key, state: ButtonState| {
        keys.write(KeyboardInput {key_code:code,logical_key:logical,state,text:None,repeat:false,window});
    };
    match c.case.as_str() {
        "join-invalid" => {
            if c.frames == 30 {
                if let Some((entity,_)) = widgets.iter().find(|(_,k)|k.0=="field:Address") {
                    focus.set(entity,FocusCause::Navigated);
                    info!("REVIEW: focus on join address");
                } else {
                    // New split navigation uses a named join action.
                    if let Some((entity,_)) = widgets.iter().find(|(_,k)| k.0=="menu:OpenJoin") {
                        focus.set(entity,FocusCause::Navigated);
                        key(KeyCode::Enter,Key::Enter,ButtonState::Pressed);
                    }
                }
            }
            if c.frames==31 {key(KeyCode::Enter,Key::Enter,ButtonState::Released);}
            if c.frames==50 {
                if let Some((entity,_)) = widgets.iter().find(|(_,k)|k.0=="field:Address") {
                    focus.set(entity,FocusCause::Navigated);
                    key(KeyCode::Enter,Key::Enter,ButtonState::Pressed);
                    info!("REVIEW: invalid join submitted through native Enter");
                }
            }
            if c.frames==51 {key(KeyCode::Enter,Key::Enter,ButtonState::Released);}
        }
        "focus-tab" => {
            if matches!(c.frames,30|45|60) {key(KeyCode::Tab,Key::Tab,ButtonState::Pressed);}
            if matches!(c.frames,31|46|61) {key(KeyCode::Tab,Key::Tab,ButtonState::Released);}
        }
        "walk" => {
            if c.frames==40 {key(KeyCode::KeyW,Key::Character("w".into()),ButtonState::Pressed);}
            if c.frames==c.target_frames.saturating_sub(8) {key(KeyCode::KeyW,Key::Character("w".into()),ButtonState::Released);}
        }
        _=>{}
    }
}
fn capture(mut commands:Commands, mut c:ResMut<Capture>, time:Res<Time<Real>>,
           focus:Res<InputFocus>, widgets:Query<&WidgetKey>,
           mut exit:MessageWriter<AppExit>) {
    c.frames+=1;
    if c.frames>20 && !c.requested {c.frame_ms.push(time.delta_secs_f64()*1000.0);}
    if c.frames>=c.target_frames && !c.requested {
        let path=c.path.clone();
        c.frame_ms.sort_by(f64::total_cmp);
        let len=c.frame_ms.len();
        if len>0{
            let p50=c.frame_ms[len/2];
            let p95=c.frame_ms[(len*95/100).min(len-1)];
            info!("REVIEW: case={} frames={} p50_ms={p50:.3} p95_ms={p95:.3} elapsed_s={:.3} focus={:?}",c.case,c.frames,c.start.elapsed().as_secs_f64(),focus.get().and_then(|e|widgets.get(e).ok()).map(|key|key.0.as_str()));
        }
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
        c.requested=true;
    }
    if c.requested && c.path.metadata().is_ok_and(|m|m.len()>1024) {exit.write(AppExit::Success);}
    else if c.frames>c.target_frames+900 {eprintln!("UI review timed out");exit.write(AppExit::error());}
}
