//! Thin adapter around E265. Its original scan and meter round 254/255 to
//! "100 %". Keep the underlying meter fraction and all other content intact.
use crate::{base_hud, cozy_hud::HudSnapshot, locale::Language, restscanner::page::thawed_percent};
pub use base_hud::{GlobalHudRead, equipment_icon};
use bevy::math::DVec3;

pub fn snapshot(read: GlobalHudRead<'_>) -> HudSnapshot {
    snapshot_with_language(read, Language::De)
}
pub fn snapshot_with_homebase(read: GlobalHudRead<'_>, home: Option<DVec3>) -> HudSnapshot {
    snapshot_with_homebase_language(read, home, Language::De)
}

pub fn snapshot_with_language(read: GlobalHudRead<'_>, lang: Language) -> HudSnapshot {
    let home = read
        .layout
        .villages()
        .iter()
        .find(|a| a.is_homebase)
        .map(|a| a.direction);
    snapshot_with_homebase_language(read, home, lang)
}

pub fn snapshot_with_homebase_language(
    read: GlobalHudRead<'_>,
    home: Option<DVec3>,
    lang: Language,
) -> HudSnapshot {
    let frost = read
        .surface
        .and_then(|s| s.frost_at(read.scan_direction.unwrap_or(read.direction)));
    let mut hud = base_hud::snapshot_with_homebase_language(read, home, lang);
    if let Some(value) = frost
        && let Some(scan) = &mut hud.scan
    {
        let n = thawed_percent(value);
        scan.detail = format!("{n} % {}", lang.text("aufgetaut", "thawed"));
        if let Some(meter) = hud.device.as_mut().and_then(|d| d.meter.as_mut()) {
            meter.label = format!("{} · {n} %", lang.text("Boden", "Ground"));
        }
    }
    hud
}
