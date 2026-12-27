//! Station enamel marks: offline SVG masters, live Lunex-panel controls.
//! No custom render pipeline: semantic buttons, accessible labels and native focus remain intact.
use super::widgets::WidgetKey;
use bevy::{prelude::*, ui_widgets::Button};

pub const TIERS: [u16; 4] = [16, 24, 48, 96];

// Exact delivered Cozy art contract, not a family-wide prefix rewrite. A new
// semantic ID needs its own art + package contract before it can opt in.
const COZY_STATUS_IDS: [&str; 22] = [
    "nav-homebase",
    "nav-map",
    "nav-shop",
    "nav-statistics",
    "resource-money",
    "resource-gas",
    "resource-plasma",
    "resource-power",
    "ice-snow",
    "ice-normal",
    "ice-glacier",
    "ice-blue",
    "ice-black",
    "ice-crystal",
    "ice-ancient",
    "ice-alien",
    "weather-clear",
    "weather-blizzard",
    "weather-fog",
    "weather-freezing-rain",
    "weather-thunderstorm",
    "warning",
];
const COZY_EQUIPMENT_IDS: [&str; 19] = [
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
    "g_klasse",
    "unimog",
    "hovercraft",
    "cessna",
    "raumschiff",
];

fn cozy_raster_path(family: &str, key: &str, tier: u16) -> Option<String> {
    if !TIERS.contains(&tier) {
        return None;
    }
    let delivered = match family {
        "status" => COZY_STATUS_IDS.iter().any(|id| {
            // In particular `ice-snow` is a BASE ID, and `ice-snow-snow`
            // its monochrome variant. Do not remove suffixes blindly.
            matches!(
                key.strip_prefix(*id),
                Some("" | "-light" | "-ink" | "-snow")
            )
        }),
        "equipment" => COZY_EQUIPMENT_IDS.contains(&key),
        _ => false,
    };
    delivered.then(|| format!("studio/cozy/icons/{family}/raster/{key}-{tier}.png"))
}

/// Physical pixels measured after UI layout (including the window's DPI and UI scale).
pub fn raster_tier(px: f32) -> u16 {
    TIERS
        .into_iter()
        .find(|&n| f32::from(n) + 0.01 >= px)
        .unwrap_or(96)
}

#[derive(Component)]
pub struct IndustrialIcon {
    family: String,
    key: String,
    logical_px: f32,
}
impl IndustrialIcon {
    pub fn new(family: impl Into<String>, key: impl Into<String>, logical_px: f32) -> Self {
        Self {
            family: family.into(),
            key: key.into(),
            logical_px,
        }
    }
    fn path(&self, tier: u16) -> String {
        cozy_raster_path(&self.family, &self.key, tier)
            .unwrap_or_else(|| format!("ui/svg/{}/raster/{}-{tier}.png", self.family, self.key))
    }
}
#[derive(Component, Default)]
struct BoundTier(u16);

pub fn icon_node(
    family: impl Into<String>,
    key: impl Into<String>,
    logical_px: f32,
) -> impl Bundle {
    (
        IndustrialIcon::new(family, key, logical_px),
        BoundTier::default(),
        Node {
            width: px(logical_px),
            height: px(logical_px),
            min_width: px(logical_px),
            flex_shrink: 0.,
            border_radius: BorderRadius::all(px(5.)),
            ..default()
        },
        ImageNode::default(),
        super::icon_motion::backing(),
        Pickable::IGNORE,
    )
}

fn bind_raster(
    server: Res<AssetServer>,
    mut icons: Query<(
        Ref<IndustrialIcon>,
        &ComputedNode,
        &mut BoundTier,
        &mut ImageNode,
    )>,
) {
    for (icon, computed, mut bound, mut node) in &mut icons {
        let size = computed.size().max_element();
        if size <= 0. && bound.0 != 0 && !icon.is_changed() {
            continue;
        }
        let tier = raster_tier(if size > 0. { size } else { icon.logical_px });
        if bound.0 != tier || icon.is_changed() {
            node.image = server.load(icon.path(tier));
            bound.0 = tier;
        }
    }
}

#[derive(Resource, Default)]
struct ReviewSize(Option<f32>);
fn review_size() -> ReviewSize {
    // Opt-in comparison of all three marks at the same physical size. Ordinary
    // sessions never read a review size or override the action semantics.
    if std::env::var_os("EISPLANET_REVIEW_PNG").is_none() {
        return ReviewSize(None);
    }
    let size = std::env::var("EISPLANET_REVIEW_ICON_PX")
        .ok()
        .and_then(|v| v.parse::<u16>().ok());
    ReviewSize(size.filter(|n| TIERS.contains(n)).map(f32::from))
}
fn decorate_buttons(
    mut commands: Commands,
    review: Res<ReviewSize>,
    ui_scale: Res<bevy::ui::UiScale>,
    window: Query<&Window, With<bevy::window::PrimaryWindow>>,
    targets: Query<(Entity, &WidgetKey), (With<Button>, Added<WidgetKey>)>,
) {
    for (button, key) in &targets {
        let names: &[&str] = match key.0.as_str() {
            "menu:Solo" if review.0.is_some() => &["rime", "pilot-torch", "kiln-bot"],
            "menu:Solo" | "menu:LoadSolo" => &["rime"],
            "shop:Tab(Werkzeuge)" => &["pilot-torch"],
            "shop:Tab(Automatisierung)" => &["kiln-bot"],
            _ => continue,
        };
        let logical_size = review.0.map_or(24., |physical| {
            let dpi = window.single().map_or(1., |w| w.scale_factor());
            physical / (dpi * ui_scale.0).max(0.01)
        });
        for (index, name) in names.iter().enumerate() {
            let child = commands
                .spawn(icon_node("foundation", *name, logical_size))
                .id();
            commands.entity(button).insert_child(index, child);
        }
    }
}
/// Diagnostic ends when all three real button textures are present and laid out.
/// Startup is measured from plugin construction; this is not GPU timestamp data.
#[derive(Resource)]
struct ProbeTimer(std::time::Instant);
fn trace_ready(
    timer: Res<ProbeTimer>,
    icons: Query<(&IndustrialIcon, &ComputedNode, &ImageNode, &BoundTier)>,
    images: Res<Assets<Image>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let mut found = Vec::new();
    for (spec, layout, image, tier) in &icons {
        if spec.family != "foundation" || layout.size().min_element() < 1. {
            continue;
        }
        if let Some(texture) = images.get(&image.image)
            && tier.0 > 0
            && texture.size() == UVec2::splat(u32::from(tier.0))
        {
            found.push((spec.key.as_str(), layout.size(), tier.0, texture.size()));
        }
    }
    if ["rime", "pilot-torch", "kiln-bot"]
        .iter()
        .all(|required| found.iter().any(|entry| entry.0 == *required))
    {
        found.sort_by_key(|r| r.0);
        info!(
            "E145_ICON_READY ms={} marks={found:?}",
            timer.0.elapsed().as_millis()
        );
        *done = true;
    }
}
pub struct IllustrationPlugin;
impl Plugin for IllustrationPlugin {
    fn build(&self, app: &mut App) {
        let review = review_size();
        if review.0.is_some() {
            app.insert_resource(ProbeTimer(std::time::Instant::now()))
                .add_systems(Last, trace_ready);
        }
        app.insert_resource(review)
            .add_systems(Update, (decorate_buttons, bind_raster).chain());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_pixel_tiers_and_scale_transitions() {
        for (physical, tier) in [
            (12., 16),
            (16., 16),
            (17., 24),
            (24., 24),
            (24.5, 48),
            (48., 48),
            (49., 96),
            (96., 96),
            (130., 96),
        ] {
            assert_eq!(raster_tier(physical), tier);
        }
    }
    #[test]
    fn file_ids_are_stable_across_scales() {
        let icon = IndustrialIcon::new("foundation", "pilot-torch", 24.);
        assert_eq!(icon.path(48), "ui/svg/foundation/raster/pilot-torch-48.png");
    }
}

#[cfg(test)]
mod cozy_icon_tests {
    use super::*;
    use crate::{
        balancing::{Balancing, catalog},
        session::types::Category,
        ui::status_icons::{StatusIcon, Variant},
    };
    use std::{collections::BTreeSet, path::Path};

    #[test]
    fn cozy_exact_semantic_domain_matches_real_catalog_and_delivered_pngs() {
        let values = Balancing::parse(include_str!("../../assets/balancing.toml")).unwrap();
        let equipment: BTreeSet<String> = [Category::Werkzeug, Category::Fahrzeug]
            .into_iter()
            .flat_map(|category| catalog::items(&values, category))
            .map(|item| item.key)
            .collect();
        assert_eq!(
            equipment,
            COZY_EQUIPMENT_IDS
                .into_iter()
                .map(str::to_owned)
                .collect::<BTreeSet<_>>()
        );
        assert_eq!(
            StatusIcon::ALL
                .into_iter()
                .map(StatusIcon::id)
                .collect::<BTreeSet<_>>(),
            COZY_STATUS_IDS.into_iter().collect::<BTreeSet<_>>()
        );
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let manifest =
            std::fs::read_to_string(root.join("studio/cozy/icons/manifest.json")).unwrap();
        let doc = include_str!("../../docs/abnahme/E191-cozy-icons-core.md");
        let mut paths = BTreeSet::new();
        let mut verify = |family: &str, key: &str, tier: u16| {
            let path = IndustrialIcon::new(family, key, 18.0).path(tier);
            assert_eq!(
                path,
                format!("studio/cozy/icons/{family}/raster/{key}-{tier}.png")
            );
            assert_eq!(
                manifest.matches(&format!("\"{path}\"")).count(),
                1,
                "missing or duplicate manifest entry: {path}"
            );
            let bytes = std::fs::read(root.join(&path)).unwrap_or_else(|e| panic!("{path}: {e}"));
            assert!(bytes.len() >= 24, "truncated PNG: {path}");
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "not PNG: {path}");
            assert_eq!(&bytes[12..16], b"IHDR");
            assert_eq!(
                u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
                u32::from(tier),
                "width: {path}"
            );
            assert_eq!(
                u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
                u32::from(tier),
                "height: {path}"
            );
            assert!(
                paths.insert(format!("assets/{path}")),
                "duplicate resolved file: {path}"
            );
        };
        for status in StatusIcon::ALL {
            for variant in [Variant::Color, Variant::Light, Variant::Ink, Variant::Snow] {
                for tier in TIERS {
                    verify("status", &status.asset_id(variant), tier);
                }
            }
        }
        for key in equipment {
            for tier in TIERS {
                verify("equipment", &key, tier);
            }
        }
        assert_eq!(paths.len(), 428);
        // The exact package handoff is itself checked, so a stale docs list
        // cannot silently ship a subset, duplicate or unrequested raster.
        let documented = doc
            .lines()
            .filter(|line| line.starts_with("assets/studio/cozy/icons/"))
            .collect::<Vec<_>>();
        assert_eq!(documented.len(), 428);
        assert_eq!(
            documented
                .into_iter()
                .map(str::to_owned)
                .collect::<BTreeSet<_>>(),
            paths
        );
    }

    #[test]
    fn cozy_only_redirects_exact_delivered_keys_variants_and_tiers() {
        for (family, key, tier) in [
            ("foundation", "pilot-torch", 48),
            ("foundation", "rime", 24),
            ("heater", "frieren", 96),
            ("heater", "heater-atlas", 48),
            ("equipment", "jetpack", 24),
            ("equipment", "gasanschluss", 48),
            ("equipment", "kleiner_roboter", 16),
            ("equipment", "atem-light", 48),
            ("equipment", "ATEM", 48),
            ("equipment", "../atem", 48),
            ("equipment", "atem.png", 48),
            ("equipment", "atem", 32),
            ("status", "nav-homebase-light-extra", 24),
            ("status", "ice-snow-snow-snow", 16),
            ("status", "weather-new", 96),
            ("status", "ice", 48),
            ("status", "ice-snow", 0),
            ("status", "nav-homebase", 128),
            ("Status", "nav-homebase", 24),
            ("unrelated", "resource-money", 48),
        ] {
            assert!(cozy_raster_path(family, key, tier).is_none());
            assert_eq!(
                IndustrialIcon::new(family, key, 18.0).path(tier),
                format!("ui/svg/{family}/raster/{key}-{tier}.png")
            );
        }
        assert_eq!(
            IndustrialIcon::new("status", "ice-snow", 18.0).path(24),
            "studio/cozy/icons/status/raster/ice-snow-24.png"
        );
        assert_eq!(
            IndustrialIcon::new("status", "ice-snow-snow", 18.0).path(24),
            "studio/cozy/icons/status/raster/ice-snow-snow-24.png"
        );
    }

    #[test]
    fn cozy_live_binding_keeps_physical_tiers_and_only_loads_selected_assets() {
        use bevy::{
            asset::{AssetApp, AssetMetaCheck, AssetPlugin},
            image::{CompressedImageFormats, ImageLoader},
        };
        use std::{
            thread,
            time::{Duration, Instant},
        };
        // Actual Bevy AssetServer/ImageLoader, no render device or UI window.
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin {
                file_path: root.to_string_lossy().into_owned(),
                watch_for_changes_override: Some(false),
                use_asset_processor_override: Some(false),
                meta_check: AssetMetaCheck::Never,
                ..default()
            },
        ))
        .init_asset::<Image>()
        .register_asset_loader(ImageLoader::new(CompressedImageFormats::NONE))
        .add_systems(Update, bind_raster);
        let entity = app
            .world_mut()
            .spawn((
                IndustrialIcon::new("status", "resource-money", 24.),
                BoundTier::default(),
                ComputedNode::default(),
                ImageNode::default(),
            ))
            .id();
        fn bound(
            app: &mut App,
            entity: Entity,
            path: &str,
            tier: u16,
        ) -> bevy::asset::AssetId<Image> {
            let start = Instant::now();
            loop {
                app.update();
                let world = app.world();
                assert_eq!(world.get::<BoundTier>(entity).unwrap().0, tier);
                let handle = &world.get::<ImageNode>(entity).unwrap().image;
                assert_eq!(handle.path().unwrap().path(), Path::new(path));
                if let Some(texture) = world.resource::<Assets<Image>>().get(handle) {
                    assert_eq!(texture.size(), UVec2::splat(u32::from(tier)));
                    return handle.id();
                }
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "actual PNG load timed out: {path}"
                );
                thread::sleep(Duration::from_millis(2));
            }
        }
        fn size(app: &mut App, entity: Entity, physical: f32) {
            app.world_mut()
                .get_mut::<ComputedNode>(entity)
                .unwrap()
                .size = Vec2::splat(physical);
        }
        let p24 = "studio/cozy/icons/status/raster/resource-money-24.png";
        let p48 = "studio/cozy/icons/status/raster/resource-money-48.png";
        let p96 = "studio/cozy/icons/status/raster/resource-money-96.png";
        let initial = bound(&mut app, entity, p24, 24); // no layout yet: logical fallback
        size(&mut app, entity, 36.0); // physical DPI/UI scale, not logical 24
        let middle = bound(&mut app, entity, p48, 48);
        assert_ne!(middle, initial);
        size(&mut app, entity, 48.0);
        assert_eq!(bound(&mut app, entity, p48, 48), middle);
        size(&mut app, entity, 0.0); // hidden/unlaid-out icon keeps previous tier
        assert_eq!(bound(&mut app, entity, p48, 48), middle);
        size(&mut app, entity, 64.0);
        assert_ne!(bound(&mut app, entity, p96, 96), middle);
        size(&mut app, entity, 17.0);
        bound(&mut app, entity, p24, 24);
        // Key/variant change at the same physical tier really rebinds.
        app.world_mut()
            .entity_mut(entity)
            .insert(IndustrialIcon::new("status", "resource-money-light", 24.));
        bound(
            &mut app,
            entity,
            "studio/cozy/icons/status/raster/resource-money-light-24.png",
            24,
        );
        app.world_mut()
            .entity_mut(entity)
            .insert(IndustrialIcon::new("equipment", "atem", 24.));
        bound(
            &mut app,
            entity,
            "studio/cozy/icons/equipment/raster/atem-24.png",
            24,
        );
        app.world_mut()
            .entity_mut(entity)
            .insert(IndustrialIcon::new("foundation", "pilot-torch", 24.));
        bound(
            &mut app,
            entity,
            "ui/svg/foundation/raster/pilot-torch-24.png",
            24,
        );
        assert!(
            app.world().resource::<Assets<Image>>().len() <= 6,
            "no eager Cozy catalogue load"
        );
    }
}
