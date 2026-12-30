//! Engine independent half of the living planet (E330, E338). Everything in
//! here is a pure function of its inputs and testable without a window.
#[path = "bvh.rs"]
pub mod bvh;
#[path = "lifecycle.rs"]
pub mod lifecycle;
#[path = "places.rs"]
pub mod places;
#[path = "roofs.rs"]
pub mod roofs;
#[path = "score.rs"]
pub mod score;
#[path = "settings.rs"]
pub mod settings;
#[path = "sight.rs"]
pub mod sight;
#[path = "wildlife.rs"]
pub mod wildlife;
