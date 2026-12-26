//! Teamkonto. STUB – Umsetzung in E07, Signaturen stehen fest.

use crate::{balancing::Balancing, session::types::*};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuyError {
    /// Auftrag wurde schon verbucht
    Duplicate,
    NotEnoughMoney,
    InvalidPrice,
}

/// Repliziert als "konto".
#[derive(Resource, Clone, Debug, Default, Serialize, Deserialize)]
pub struct Ledger {
    pub money: f64,
    /// Zahl der vergüteten Abschlüsse
    pub completed: u32,
    /// Bisherige Einnahmen insgesamt
    pub earned: f64,
    /// Letzter ausgezahlter Abschluss: Feld, Bonus
    pub last_bonus: Option<(HexId, f64)>,
}

#[allow(unused_variables)]
impl Ledger {
    pub fn next_bonus(&self, values: &Balancing) -> f64 {
        values.wirtschaft.bonus_grundwert + self.completed as f64 * values.wirtschaft.bonus_anstieg
    }
    /// Bucht höchstens einmal je Auftrag. Bei Fehlern bleibt alles unverändert.
    /// Erst alle fachlichen Voraussetzungen prüfen, dann als letzten Schritt kaufen.
    pub fn buy(&mut self, order: OrderId, price: f64) -> Result<(), BuyError> {
        Err(BuyError::NotEnoughMoney)
    }
}

pub struct LedgerPlugin;

impl Plugin for LedgerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Ledger>();
    }
}
