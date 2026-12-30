//! Small, deterministic tests of the exact Forest gesture and wire modules.
//! No window, assets outside the checkout, player profiles, or second clock.
#![allow(dead_code, unused_imports)]
#[path = "../src/forest_planet/coop_gestures/authority.rs"]
mod gestures;
use gestures::motion;
#[path = "../src/forest_planet/global_swim_pose.rs"]
mod global_swim_pose;
#[path = "../src/forest_planet/global_world_time.rs"]
mod global_world_time;
#[path = "../src/forest_planet/coop_gestures/ik.rs"]
mod ik;
#[path = "../src/forest_planet/coop_gestures/joints.rs"]
mod joints;
#[path = "../src/forest_planet/replica.rs"]
mod replica;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
#[path = "../src/forest_planet/transport.rs"]
mod transport;

fn main() {}
