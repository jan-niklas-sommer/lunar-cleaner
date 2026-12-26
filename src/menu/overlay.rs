//! Gemeinsame lesbare Flächen-/Geldhinweise.
pub fn money(n: f64) -> String {
    if n.abs() < 1. {
        format!("{n:.3}")
    } else {
        format!("{n:.2}")
    }
}
