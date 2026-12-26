//! Shop-Vergleich aus denselben Host-Spielwerten wie die Wirtschaft.
pub fn missing_area(price: f64, balance: f64, rate: f64) -> Option<f64> {
    (price.is_finite() && balance.is_finite() && rate.is_finite() && rate > 0.)
        .then(|| ((price - balance).max(0.)) / rate)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fehlende_flaeche_aus_teamgeld() {
        assert!((missing_area(0.3, 0.1, 1.).unwrap() - 0.2).abs() < 1e-10);
        assert_eq!(missing_area(0.3, 0.5, 1.), Some(0.));
        assert_eq!(missing_area(0.3, 0.1, 0.), None);
    }
}
