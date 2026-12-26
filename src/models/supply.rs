//! E47: Gemeinsame GLB-Schlüssel für gebaute und vorläufige Anlagen.
use super::registry::ModelSlot;
use crate::supply::placement::BuildMode;

pub fn building_slot(mode: BuildMode) -> Option<ModelSlot> {
    let (key, path) = match mode {
        BuildMode::Off => return None,
        BuildMode::Gasanschluss => ("gasanschluss", "models/supply/gasanschluss.glb"),
        BuildMode::Pipeline => ("pipeline", "models/supply/pipeline.glb"),
        BuildMode::Solarzelle => ("solarzelle", "models/supply/solarzelle.glb"),
        BuildMode::Speicher => ("speicher", "models/supply/speicher.glb"),
    };
    Some(ModelSlot::new(key, path))
}
pub fn pipe_slot(coupling: bool) -> ModelSlot {
    if coupling {
        ModelSlot::new("rohr_muffe", "models/supply/coupling.glb")
    } else {
        ModelSlot::new("rohr_segment", "models/supply/pipe.glb")
    }
}
pub fn gas_field_slot() -> ModelSlot {
    ModelSlot::new("gasfeld_frei", "models/supply/gasfeld.glb")
}
