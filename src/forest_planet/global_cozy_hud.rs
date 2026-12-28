//! E265 native adapter for the existing Studio field HUD. Presentation only.
use crate::{
    cozy_hud::{DeviceView, HudSnapshot, MeterView, NoticeView, ScanView},
    layout::ForestLayout,
    preview_economy::{ForestEconomy, ForestTool},
    preview_story::StoryHud,
    thaw::{FULL_FROST, FrostSurface},
};
use bevy::math::DVec3;

pub struct GlobalHudRead<'a> {
    pub active: bool,
    pub vehicle_mode: bool,
    pub economy: Option<&'a ForestEconomy>,
    /// Guest supplies only its actual selected/confirmed catalog identity.
    pub selected_tool: Option<&'a ForestTool>,
    pub story: Option<StoryHud>,
    pub surface: Option<&'a FrostSurface>,
    pub layout: &'a ForestLayout,
    pub direction: DVec3,
    pub scan_direction: Option<DVec3>,
    pub reticle: bool,
    pub reduced_motion: bool,
    pub notice: Option<NoticeView>,
}
const TOOLS: [&str; 14] = [
    "atem",
    "feuerstock",
    "feuerzeug",
    "sturmfeuerzeug",
    "bunsenbrenner",
    "unkrautbrenner",
    "doppel_unkrautbrenner",
    "flammenwerfer",
    "grosser_flammenwerfer",
    "lava_gun",
    "lavawerfer",
    "plasmapistole",
    "plasmagewehr",
    "plasmawerfer",
];
/// Approved Studio raster semantic, no arbitrary asset path from tool data.
pub fn equipment_icon(id: &str) -> Option<String> {
    TOOLS
        .contains(&id)
        .then(|| format!("studio/cozy/icons/equipment/raster/{id}-48.png"))
}
fn de(n: f64, digits: usize) -> String {
    format!("{n:.digits$}").replace('.', ",")
}
fn valid_dir(d: DVec3) -> Option<DVec3> {
    (d.is_finite() && d.length_squared() > 0.0).then(|| d.normalize())
}
fn home_distance(layout: &ForestLayout, direction: DVec3) -> Option<f64> {
    let d = valid_dir(direction)?;
    let home = layout.villages().iter().find(|v| v.is_homebase)?;
    Some(
        layout.radius_m()
            * d.cross(home.direction)
                .length()
                .atan2(d.dot(home.direction)),
    )
}
pub fn snapshot(v: GlobalHudRead<'_>) -> HudSnapshot {
    if !v.active {
        return HudSnapshot::default();
    }
    let wallet = (!v.vehicle_mode)
        .then(|| {
            v.economy.map(|e| {
                if e.sandbox() {
                    "Sandbox".into()
                } else {
                    de(e.balance(), 2)
                }
            })
        })
        .flatten();
    // Host paid area is already authoritative and O(1); never rescan the
    // sparse globe per rendered HUD frame. Guest without story stays absent.
    let actual_area = v.economy.map(|e| e.area());
    let next_goal = v
        .story
        .map(|s| {
            format!(
                "{} m² · {}/{} Dörfer",
                de(s.planet_thawed.as_m2(), 2),
                s.villages_restored,
                s.villages_total
            )
        })
        .or_else(|| actual_area.map(|area| format!("{} m² aufgetaut", de(area, 2))));
    let radio =
        home_distance(v.layout, v.direction).map(|dist| format!("Basis · {} m", de(dist, 0)));
    let tool = v.selected_tool.or_else(|| v.economy.map(|e| e.selected()));
    let scan = v.surface.and_then(|s| {
        let d = valid_dir(v.scan_direction.unwrap_or(v.direction))?;
        let cell = s.cell_at(d)?;
        let frost = s.frost_cell(cell)?;
        let thaw = 1.0 - f32::from(frost) / f32::from(FULL_FROST);
        Some((
            ScanView {
                title: if v.scan_direction.is_some() {
                    "Bodenprobe".into()
                } else {
                    "Boden unter dir".into()
                },
                material: if frost == 0 {
                    "Aufgetaut".into()
                } else if frost == FULL_FROST {
                    "Schneedecke".into()
                } else {
                    "Schnee schmilzt".into()
                },
                detail: format!("{:.0} % aufgetaut", 100.0 * thaw),
                icon: (frost > 0).then(|| "studio/cozy/icons/status/raster/ice-snow-48.png".into()),
            },
            thaw,
        ))
    });
    let device = (!v.vehicle_mode)
        .then(|| {
            tool.and_then(|t| {
                Some(DeviceView {
                    category: "Werkzeug".into(),
                    name: t.name.clone(),
                    icon: equipment_icon(&t.id)?,
                    meter: scan.as_ref().map(|(_, fraction)| MeterView {
                        label: format!("Boden · {:.0} %", 100.0 * fraction),
                        fraction: *fraction,
                    }),
                })
            })
        })
        .flatten();
    // The existing fleet cockpit owns its wallet, device and aim; only the
    // independent home radio and validated notice remain visible while driving.
    HudSnapshot {
        active: true,
        wallet,
        next_goal,
        radio,
        device,
        scan: if v.vehicle_mode {
            None
        } else {
            scan.map(|x| x.0)
        },
        notice: v.notice,
        reticle: v.reticle && !v.vehicle_mode,
        reduced_motion: v.reduced_motion,
    }
}
