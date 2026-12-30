//! One integer display rule: a positive frost quantum never displays 100%.
pub fn thawed_percent(frost: u8) -> u16 {
    let full = crate::thaw::FULL_FROST;
    (u16::from(full - frost) * 100) / u16::from(full)
}
