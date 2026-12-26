//! Formatiert nur bestätigte gemeinsame Siegwerte.
pub fn summary(area: f64, fields: u32, money: f64) -> String {
    format!("{area:.2} m² frei · {fields} Felder · {money:.2} Teamgeld")
}
