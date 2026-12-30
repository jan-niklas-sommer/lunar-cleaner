//! Targeted off-screen review of the actual GLBs and production joint layer.
//! cargo run --example forest_gestures_review -- EMPTY_OUTPUT_DIRECTORY [clip]
//! Never opens a player profile, socket, game window or sound device.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_swim_pose.rs"]
mod global_swim_pose;
#[path = "../src/forest_planet/coop_gestures/ik.rs"]
mod ik;
#[path = "../src/forest_planet/coop_gestures/joints.rs"]
mod joints;
#[path = "../src/forest_planet/coop_gestures/motion.rs"]
mod motion;

use bevy::app::AppExit;
use std::path::PathBuf;
#[path = "support/forest_session_gestures/review.rs"]
mod review;

fn main() -> AppExit {
    let mut args = std::env::args_os().skip(1);
    let output = PathBuf::from(args.next().expect("empty output directory"));
    let clip = args.next().is_some_and(|s| s == "clip");
    review::run(output, clip, 1280, 720, |_| {})
}
