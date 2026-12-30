//! E265 native adapter for the existing Studio field HUD. Presentation only.
#[path = "restscanner/percent.rs"]
mod frost_percent;
use frost_percent::thawed_percent;

use crate::{
    cozy_hud::{DeviceView, HudSnapshot, MeterView, NoticeView, ScanView},
    layout::ForestLayout,
    locale::Language,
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
fn valid_dir(d: DVec3) -> Option<DVec3> {
    (d.is_finite() && d.length_squared() > 0.0).then(|| d.normalize())
}
fn home_distance(radius_m:f64,direction:DVec3,home:DVec3)->Option<f64>{
    if !radius_m.is_finite()||radius_m<=0.||!home.is_finite()||!home.is_normalized(){return None;}
    let d=valid_dir(direction)?;
    Some(radius_m*d.cross(home).length().atan2(d.dot(home)))
}
// Village restoration is an intermediate milestone (98%), not planet
// completion. Use the actual confirmed story flag AND exact integer total;
// neither a rounded percentage nor the wallet may declare victory.
#[cfg(test)]
fn story_goal(s:StoryHud)->String{story_goal_localized(s,Language::De)}
fn story_goal_localized(s: StoryHud,lang:Language) -> String {
    if s.planet_restored && s.planet_total.0 > 0 && s.planet_thawed == s.planet_total {
        return lang.text("Waldplanet komplett eisfrei","Planet completely thawed").into();
    }
    format!(
        "{} m² · {}/{} {}",
        lang.plain_decimal(s.planet_thawed.as_m2(), 2),
        s.villages_restored,
        s.villages_total,
        lang.text("Dörfer","villages"),
    )
}
pub fn snapshot(v: GlobalHudRead<'_>) -> HudSnapshot {
    snapshot_with_language(v,Language::De)
}
/// Same actual confirmed source, only presentation language changes.
pub fn snapshot_with_language(v:GlobalHudRead<'_>,lang:Language)->HudSnapshot{
    let home=v.layout.villages().iter().find(|a|a.is_homebase).map(|a|a.direction);
    snapshot_with_homebase_language(v,home,lang)
}
/// The normal-world caller supplies the actual owner-confirmed standalone
/// Homebase direction. None deliberately hides radio rather than replacing
/// a missing selected original base with the historical home village.
pub fn snapshot_with_homebase(v:GlobalHudRead<'_>,homebase_direction:Option<DVec3>)->HudSnapshot{
    snapshot_with_homebase_language(v,homebase_direction,Language::De)
}
/// NoticeView already contains a typed owner's localized text. Never infer
/// commands or attempt to rewrite arbitrary errors/private IDs here.
pub fn snapshot_with_homebase_language(v:GlobalHudRead<'_>,homebase_direction:Option<DVec3>,lang:Language)->HudSnapshot{
    if !v.active {
        return HudSnapshot::default();
    }
    let wallet = (!v.vehicle_mode)
        .then(|| {
            v.economy.map(|e| {
                if e.sandbox() {
                    "Sandbox".into()
                } else {
                    lang.plain_decimal(e.balance(), 2)
                }
            })
        })
        .flatten();
    // Host paid area is already authoritative and O(1); never rescan the
    // sparse globe per rendered HUD frame. Guest without story stays absent.
    let actual_area = v.economy.map(|e| e.area());
    let next_goal = v
        .story
        .map(|s|story_goal_localized(s,lang))
        .or_else(|| actual_area.map(|area| match lang{
            Language::De=>format!("{} m² aufgetaut",lang.plain_decimal(area,2)),
            Language::En=>format!("{} m² thawed",lang.plain_decimal(area,2)),
        }));
    let radio =
        homebase_direction.and_then(|home|home_distance(v.layout.radius_m(),v.direction,home))
            .map(|dist|format!("{} · {} m",lang.text("Basis","Base"),lang.plain_decimal(dist,0)));
    let tool = v.selected_tool.or_else(|| v.economy.map(|e| e.selected()));
    let scan = v.surface.and_then(|s| {
        let d = valid_dir(v.scan_direction.unwrap_or(v.direction))?;
        let cell = s.cell_at(d)?;
        let frost = s.frost_cell(cell)?;
        let thaw = 1.0 - f32::from(frost) / f32::from(FULL_FROST);
        let percentage = thawed_percent(frost);
        Some((
            ScanView {
                title: if v.scan_direction.is_some() {
                    lang.text("Bodenprobe","Ground sample").into()
                } else {
                    lang.text("Boden unter dir","Ground beneath you").into()
                },
                material: if frost == 0 {
                    lang.text("Aufgetaut","Thawed").into()
                } else if frost == FULL_FROST {
                    lang.text("Schneedecke","Snow cover").into()
                } else {
                    lang.text("Schnee schmilzt","Melting snow").into()
                },
                detail: format!("{percentage} % {}",lang.text("aufgetaut","thawed")),
                icon: (frost > 0).then(|| "studio/cozy/icons/status/raster/ice-snow-48.png".into()),
            },
            thaw,
            percentage,
        ))
    });
    let device = (!v.vehicle_mode)
        .then(|| {
            tool.and_then(|t| {
                Some(DeviceView {
                    category: lang.text("Werkzeug","Tool").into(),
                    name: lang.equipment_name(&t.id,&t.name),
                    icon: equipment_icon(&t.id)?,
                    meter: scan.as_ref().map(|(_, fraction, percentage)| MeterView {
                        label: format!("{} · {percentage} %",lang.text("Boden","Ground")),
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

#[cfg(test)]
mod story_goal_tests {
    use super::*;
    use crate::progression::{AreaUnits, ProgressWorldId};

    #[test]
    fn radio_uses_explicit_body_direction_not_the_old_village(){
        let radius=2000.;let angle:f64=180./radius;
        let base=DVec3::new(angle.cos(),angle.sin(),0.);
        assert_eq!(home_distance(radius,DVec3::X,DVec3::X),Some(0.));
        assert!((home_distance(radius,DVec3::X,base).unwrap()-180.).abs()<1e-8);
        assert_eq!(home_distance(radius,DVec3::X,DVec3::ZERO),None);
    }

    #[test]
    fn exact_planet_flag_and_total_not_village_milestone() {
        // Presentation fixture only; no synthetic progression or reward.
        let mut read = StoryHud {
            world: ProgressWorldId { seed: 1, layout_version: 1, layout_fingerprint: 1 },
            planet_thawed: AreaUnits(980_000), planet_total: AreaUnits(1_000_000),
            planet_fraction_ppm: 980_000, villages_total: 24, villages_restored: 24,
            planet_restored: false, nearby: None,
        };
        let victory = "Waldplanet komplett eisfrei";
        assert!(victory.chars().count() <= 29);
        assert_ne!(story_goal(read), victory);
        read.planet_restored = true;
        assert_ne!(story_goal(read), victory);
        read.planet_thawed = read.planet_total;
        read.planet_fraction_ppm = 1_000_000;
        assert_eq!(story_goal(read), victory);
        assert_eq!(story_goal_localized(read,Language::En),"Planet completely thawed");
        read.planet_restored = false;
        assert_ne!(story_goal(read), victory);
        read.planet_restored = true;
        read.planet_thawed = AreaUnits::ZERO;
        read.planet_total = AreaUnits::ZERO;
        assert_ne!(story_goal(read), victory);
    }
}
