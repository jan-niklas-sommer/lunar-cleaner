//! Opt-in local screenshot-only menu acceptance (not active in regular play).
use bevy::{
    app::AppExit,
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use std::path::PathBuf;
#[derive(Resource)]
struct Capture {
    path: PathBuf,
    frames: u32,
    requested: bool,
}
pub fn size() -> (u32, u32) {
    let configured = std::env::var("EISPLANET_REVIEW_SIZE").ok();
    configured
        .as_deref()
        .and_then(|s| s.split_once('x'))
        .and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?)))
        .filter(|&(w, h)| w >= 640 && w <= 4000 && h >= 480 && h <= 2500)
        .unwrap_or((1600, 900))
}
pub fn install(app: &mut App) {
    if let Some(path) = std::env::var_os("EISPLANET_REVIEW_PNG").map(PathBuf::from) {
        if path.exists() {
            eprintln!("Review path already exists; no capture");
            return;
        }
        app.insert_resource(Capture {
            path,
            frames: 0,
            requested: false,
        })
        .add_systems(Update, capture);
    }
}
fn capture(mut commands: Commands, mut c: ResMut<Capture>, mut exit: MessageWriter<AppExit>) {
    c.frames += 1;
    if c.frames >= 100 && !c.requested {
        let path = c.path.clone();
        commands
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(path));
        c.requested = true;
    }
    if c.requested && c.path.metadata().is_ok_and(|m| m.len() > 1024) {
        exit.write(AppExit::Success);
    } else if c.frames > 1000 {
        eprintln!("UI review timed out");
        exit.write(AppExit::error());
    }
}
