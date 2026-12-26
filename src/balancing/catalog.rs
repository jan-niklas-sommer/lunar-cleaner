//! Katalog: Reihenfolge, Anzeigenamen und Preise aller Artikel.
//! STUB – Umsetzung in E03, Signaturen stehen fest.

use super::Balancing;
use crate::session::types::{Category, ItemKey, UpgradePath};

/// Alle Artikel einer Kategorie, nach Preis aufsteigend.
pub fn items(_values: &Balancing, _category: Category) -> Vec<ItemKey> {
    Vec::new()
}

/// Lesbarer deutscher Name, auch für `preis`-lose Schlüssel.
pub fn display_name(key: &str) -> String {
    key.to_owned()
}

pub fn price(_values: &Balancing, _item: &ItemKey) -> Option<f64> {
    None
}

/// Preis der nächsten Stufe bei aktueller Stufe 0..=3. `None`, wenn voll
/// ausgebaut oder der Pfad nichts bewirkt (Nullbreite).
pub fn upgrade_price(
    _values: &Balancing,
    _vehicle: &str,
    _path: UpgradePath,
    _level: u8,
) -> Option<f64> {
    None
}
