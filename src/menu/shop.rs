//! Shop-Vergleich aus denselben Host-Spielwerten wie die Wirtschaft.
pub fn missing_area(price: f64, balance: f64, rate: f64) -> Option<f64> {
    (price.is_finite() && balance.is_finite() && rate.is_finite() && rate > 0.)
        .then(|| ((price - balance).max(0.)) / rate)
}
