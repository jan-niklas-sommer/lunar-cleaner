//! E147: semantic status-icon IDs and presentation-only adapters for actual UI.
//! Material/weather catalogue remains a deliberate review preview until the
//! relevant simulation/Scanner tickets implement live data. No game rules here.
use crate::{
    balancing::Balancing,
    menu::{
        illustration::{IndustrialIcon, icon_node},
        theme::{self, TypeRole},
    },
    session::{GameState, LocalPlayer, Players},
    vehicles::fleet::Fleet,
};
use bevy::{ecs::hierarchy::ChildSpawnerCommands, prelude::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatusIcon {
    Homebase,
    Map,
    Shop,
    Statistics,
    Money,
    Gas,
    Plasma,
    Power,
    Snow,
    Ice,
    Glacier,
    BlueIce,
    BlackIce,
    CrystalIce,
    AncientIce,
    AlienIce,
    Clear,
    Blizzard,
    Fog,
    FreezingRain,
    Thunderstorm,
    Warning,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variant {
    Color,
    Light,
    Ink,
    Snow,
}

impl StatusIcon {
    pub const ALL: [Self; 22] = [
        Self::Homebase,
        Self::Map,
        Self::Shop,
        Self::Statistics,
        Self::Money,
        Self::Gas,
        Self::Plasma,
        Self::Power,
        Self::Snow,
        Self::Ice,
        Self::Glacier,
        Self::BlueIce,
        Self::BlackIce,
        Self::CrystalIce,
        Self::AncientIce,
        Self::AlienIce,
        Self::Clear,
        Self::Blizzard,
        Self::Fog,
        Self::FreezingRain,
        Self::Thunderstorm,
        Self::Warning,
    ];
    pub const fn id(self) -> &'static str {
        match self {
            Self::Homebase => "nav-homebase",
            Self::Map => "nav-map",
            Self::Shop => "nav-shop",
            Self::Statistics => "nav-statistics",
            Self::Money => "resource-money",
            Self::Gas => "resource-gas",
            Self::Plasma => "resource-plasma",
            Self::Power => "resource-power",
            Self::Snow => "ice-snow",
            Self::Ice => "ice-normal",
            Self::Glacier => "ice-glacier",
            Self::BlueIce => "ice-blue",
            Self::BlackIce => "ice-black",
            Self::CrystalIce => "ice-crystal",
            Self::AncientIce => "ice-ancient",
            Self::AlienIce => "ice-alien",
            Self::Clear => "weather-clear",
            Self::Blizzard => "weather-blizzard",
            Self::Fog => "weather-fog",
            Self::FreezingRain => "weather-freezing-rain",
            Self::Thunderstorm => "weather-thunderstorm",
            Self::Warning => "warning",
        }
    }
    pub const fn label(self) -> &'static str {
        match self {
            Self::Homebase => "Homebase",
            Self::Map => "Karte",
            Self::Shop => "Werkbank",
            Self::Statistics => "Statistiken",
            Self::Money => "Teamgeld",
            Self::Gas => "Gas",
            Self::Plasma => "Plasma",
            Self::Power => "Strom",
            Self::Snow => "Schnee",
            Self::Ice => "Normales Eis",
            Self::Glacier => "Gletschereis",
            Self::BlueIce => "Blaueis",
            Self::BlackIce => "Schwarzeis",
            Self::CrystalIce => "Kristalleis",
            Self::AncientIce => "Uraltes Eis",
            Self::AlienIce => "Alien-Eis",
            Self::Clear => "Klar",
            Self::Blizzard => "Schneesturm",
            Self::Fog => "Nebel",
            Self::FreezingRain => "Eisregen",
            Self::Thunderstorm => "Gewitter",
            Self::Warning => "Warnung",
        }
    }
    pub fn asset_id(self, variant: Variant) -> String {
        format!(
            "{}{}",
            self.id(),
            match variant {
                Variant::Color => "",
                Variant::Light => "-light",
                Variant::Ink => "-ink",
                Variant::Snow => "-snow",
            }
        )
    }
    pub fn bundle(self, variant: Variant, px: f32) -> impl Bundle {
        (
            icon_node("status", self.asset_id(variant), px),
            StatusGlyph(self),
        )
    }
}

/// Stable E93 `MaterialId::key()` adapter; future E106 Scanner passes the
/// actual sampled material key rather than guessing from a translated label.
/// Unknown IDs have no matching icon and must not silently become normal ice.
pub fn for_material_key(key: &str) -> Option<StatusIcon> {
    Some(match key {
        "schnee" => StatusIcon::Snow,
        "eis" => StatusIcon::Ice,
        "gletschereis" => StatusIcon::Glacier,
        "blaueis" => StatusIcon::BlueIce,
        "schwarzeis" => StatusIcon::BlackIce,
        "kristalleis" => StatusIcon::CrystalIce,
        "uralt_eis" => StatusIcon::AncientIce,
        "alien_eis" => StatusIcon::AlienIce,
        _ => return None,
    })
}

// A/B capture is explicit and confined to the screenshot fixture. It changes no
// normal menu, neither simulation values nor layout hit targets.
pub fn enabled() -> bool {
    !(std::env::var_os("EISPLANET_REVIEW_PNG").is_some()
        && std::env::var("EISPLANET_REVIEW_STATUS_NOICONS").as_deref() == Ok("1"))
}

#[derive(Component)]
struct StatusGlyph(StatusIcon);

fn row_node() -> impl Bundle {
    (
        Node {
            align_items: AlignItems::Center,
            column_gap: px(7.),
            ..default()
        },
        Pickable::IGNORE,
    )
}

/// The same native semantic label is still present, accessible and not reflowed
/// by a separate animation. This is purely a decorative icon beside text.
pub fn heading(parent: &mut ChildSpawnerCommands, icon: StatusIcon, text: &str, role: TypeRole) {
    if !enabled() {
        theme::label(parent, text, role);
        return;
    }
    parent.spawn(row_node()).with_children(|row| {
        row.spawn(icon.bundle(Variant::Color, 18.));
        theme::label(row, text, role);
    });
}

pub fn label_row(
    parent: &mut ChildSpawnerCommands,
    icon: StatusIcon,
    size: f32,
    label: impl Bundle,
) {
    if !enabled() {
        parent.spawn(label);
        return;
    }
    parent.spawn(row_node()).with_children(|row| {
        row.spawn(icon.bundle(Variant::Color, size));
        row.spawn(label);
    });
}

/// The energy icon is bound only to the same actual vehicle setting as the HUD
/// AKKU/TANK value. No prediction, matching from the caption, or fake resource.
#[derive(Component)]
struct HudEnergyIcon(StatusIcon);

pub fn energy_row(parent: &mut ChildSpawnerCommands, label: impl Bundle) {
    if !enabled() {
        parent.spawn(label);
        return;
    }
    parent.spawn(row_node()).with_children(|row| {
        row.spawn((
            StatusIcon::Gas.bundle(Variant::Color, 18.),
            HudEnergyIcon(StatusIcon::Gas),
        ));
        row.spawn(label);
    });
}

fn refresh_energy_icon(
    values: Res<Balancing>,
    players: Res<Players>,
    local: Res<LocalPlayer>,
    fleet: Res<Fleet>,
    mut icons: Query<(&mut IndustrialIcon, &mut HudEnergyIcon, &mut StatusGlyph)>,
) {
    let Some(vehicle) = players
        .get(local.0)
        .and_then(|p| p.vehicle)
        .and_then(|id| fleet.all.get(&id))
    else {
        return;
    };
    let settings = vehicle.settings(&values);
    let icon = if settings.akku_kwh.is_some() {
        StatusIcon::Power
    } else if settings.tank_l.is_some() {
        StatusIcon::Gas
    } else {
        return;
    };
    for (mut image, mut marker, mut glyph) in &mut icons {
        if marker.0 != icon {
            marker.0 = icon;
            glyph.0 = icon;
            *image = IndustrialIcon::new("status", icon.id(), 18.);
        }
    }
}

fn review_enabled() -> bool {
    std::env::var_os("EISPLANET_REVIEW_PNG").is_some()
}

/// The explicitly opted-in design catalogue is a standalone native review,
/// not a gameplay overlay. Hide the regular HUD only in that capture.
pub fn catalogue_requested() -> bool {
    review_enabled() && std::env::var("EISPLANET_REVIEW_STATUS_CATALOG").as_deref() == Ok("1")
}

// Only when explicitly requested in the isolated native screenshot process.
// This is an appearance test against low light, not a claim of E126 weather.
fn dark_appearance_fixture(
    mut ambient: ResMut<GlobalAmbientLight>,
    mut sun: Query<&mut DirectionalLight>,
) {
    ambient.color = Color::srgb(0.35, 0.46, 0.70);
    ambient.brightness = 3.;
    for mut light in &mut sun {
        light.illuminance = 0.;
    }
    info!(
        "E147: isolated review with directional illumination disabled, no weather/lighting history changed"
    );
}

// An explicit local design review overlay, never visible to ordinary players.
// Live material/weather data are absent until E93/E106/E127.
fn spawn_catalogue(mut commands: Commands) {
    commands
        .spawn((
            Name::new("E147 Symbolvorschau — keine Livewerte"),
            Node {
                position_type: PositionType::Absolute,
                right: px(14.),
                top: px(14.),
                width: px(516.),
                max_width: percent(75.),
                padding: UiRect::all(px(14.)),
                row_gap: px(7.),
                border: UiRect::all(px(1.)),
                border_radius: BorderRadius::all(px(8.)),
                flex_direction: FlexDirection::Column,
                ..default()
            },
            BackgroundColor(Color::srgb(0.028, 0.063, 0.094)),
            BorderColor::all(theme::LINE),
            GlobalZIndex(110),
            Pickable::IGNORE,
            DespawnOnExit(GameState::Playing),
        ))
        .with_children(|panel| {
            theme::label(panel, "STATIONSARCHIV / SYMBOLVORSCHAU", TypeRole::Overline);
            theme::label(
                panel,
                "Keine Livewerte — Materialscanner und Wetter noch offen",
                TypeRole::Caption,
            );
            panel
                .spawn((
                    Node {
                        column_gap: px(16.),
                        align_items: AlignItems::Start,
                        ..default()
                    },
                    Pickable::IGNORE,
                ))
                .with_children(|columns| {
                    let column = || {
                        (
                            Node {
                                flex_grow: 1.,
                                flex_basis: px(0.),
                                min_width: px(0.),
                                flex_direction: FlexDirection::Column,
                                row_gap: px(3.),
                                ..default()
                            },
                            Pickable::IGNORE,
                        )
                    };
                    columns.spawn(column()).with_children(|left| {
                        catalogue_group(left, "NAVIGATION", &StatusIcon::ALL[0..4]);
                        catalogue_group(left, "EISSORTEN (E93/E106)", &StatusIcon::ALL[8..16]);
                    });
                    columns.spawn(column()).with_children(|right| {
                        catalogue_group(right, "RESSOURCEN", &StatusIcon::ALL[4..8]);
                        catalogue_group(right, "WETTER (E127)", &StatusIcon::ALL[16..22]);
                    });
                });
        });
}
fn catalogue_group(parent: &mut ChildSpawnerCommands, label: &str, entries: &[StatusIcon]) {
    theme::label(parent, label, TypeRole::Overline);
    for &entry in entries {
        parent.spawn(row_node()).with_children(|row| {
            row.spawn(entry.bundle(Variant::Color, 24.));
            theme::label(row, entry.label(), TypeRole::Caption);
        });
    }
}

// Real screenshot readiness: unique semantic IDs with the actual physical Bevy
// node extent and the image asset decoded to the tier selected by E145.
fn trace_status_ready(
    mode: Res<crate::input::InputMode>,
    icons: Query<(
        &StatusGlyph,
        &ComputedNode,
        &ImageNode,
        &InheritedVisibility,
    )>,
    images: Res<Assets<Image>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let desired_mode = if std::env::var("EISPLANET_REVIEW_CASE").as_deref() == Ok("map") {
        crate::input::InputMode::Map
    } else {
        crate::input::InputMode::Play
    };
    if *mode != desired_mode {
        return;
    }
    let mut keys = std::collections::BTreeMap::new();
    for (glyph, node, image, visible) in &icons {
        let size = node.size();
        if !visible.get() || size.min_element() < 1. {
            continue;
        }
        let tier = crate::menu::illustration::raster_tier(size.max_element());
        if let Some(texture) = images.get(&image.image)
            && texture.size() == UVec2::splat(u32::from(tier))
        {
            keys.insert(glyph.0.id(), (size, tier));
        }
    }
    let expected: &[StatusIcon] =
        if std::env::var("EISPLANET_REVIEW_STATUS_CATALOG").as_deref() == Ok("1") {
            &StatusIcon::ALL
        } else if desired_mode == crate::input::InputMode::Map {
            &[StatusIcon::Homebase, StatusIcon::Map, StatusIcon::Gas]
        } else {
            &[
                StatusIcon::Money,
                StatusIcon::Statistics,
                StatusIcon::Map,
                StatusIcon::Shop,
            ]
        };
    if expected.iter().all(|icon| keys.contains_key(icon.id())) {
        info!(
            "E147_STATUS_READY visible={} expected={} mode={:?} sizes={keys:?}",
            keys.len(),
            expected.len(),
            desired_mode
        );
        *done = true;
    }
}
// Save creation for the comparison is deliberately opt-in, requires the
// normal explicit --solo --save-and-exit test path, and leaves no state in live
// play. Both the prior and revised binary subsequently load the exact same
// saved seed and player pose on open ice (not the station interior).
fn open_ice_save_fixture(world: &mut World) {
    use crate::{
        planet::grid::PlanetGrid,
        player::controller::LocalBody,
        session::{
            Outbox, Role, SnapshotEpoch,
            types::{ActionKind, PlayerPose, WalkIntent},
        },
    };
    use bevy::math::DVec3;
    if *world.resource::<Role>() != Role::Solo {
        return;
    }
    let id = world.resource::<LocalPlayer>().0;
    let radius = world.resource::<PlanetGrid>().radius();
    let Some(player) = world.resource::<Players>().get(id) else {
        return;
    };
    let up = player.pose.pos.normalize_or(DVec3::Y);
    let forward = (player.pose.look - up * player.pose.look.dot(up))
        .normalize_or(up.any_orthonormal_vector());
    let target = crate::tools::use_tool::travel(up, forward, 42., radius);
    let heading =
        (forward - target * forward.dot(target)).normalize_or(target.any_orthonormal_vector());
    let pitch = (-23.0_f64).to_radians();
    let pose = PlayerPose {
        pos: target * radius,
        look: heading * pitch.cos() + target * pitch.sin(),
    };
    if let Some(player) = world.resource_mut::<Players>().get_mut(id) {
        player.pose = pose;
        player.reset_motion(radius);
    }
    let epoch = world.resource::<SnapshotEpoch>().0.wrapping_add(1);
    world.resource_mut::<SnapshotEpoch>().0 = epoch;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    world
        .resource_mut::<Outbox>()
        .push(ActionKind::Walk(WalkIntent {
            look: pose.look,
            enabled: true,
            ..default()
        }));
    info!("E147: isolated save fixture on open ice, 42 m from starting pose");
}

pub struct StatusIconsPlugin;
impl Plugin for StatusIconsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            refresh_energy_icon.run_if(in_state(GameState::Playing)),
        );
        if std::env::var("EISPLANET_REVIEW_STATUS_OPEN_ICE_FIXTURE").as_deref() == Ok("1")
            && std::env::args().any(|a| a == "--save-and-exit")
            && std::env::args().any(|a| a == "--solo")
        {
            app.add_systems(OnEnter(GameState::Playing), open_ice_save_fixture);
        }
        if review_enabled() && enabled() {
            app.add_systems(
                Last,
                trace_status_ready.run_if(in_state(GameState::Playing)),
            );
        }
        if catalogue_requested() {
            app.add_systems(OnEnter(GameState::Playing), spawn_catalogue);
        }
        if review_enabled() && std::env::var("EISPLANET_REVIEW_STATUS_DARK").as_deref() == Ok("1") {
            app.add_systems(OnEnter(GameState::Playing), dark_appearance_fixture);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{collections::BTreeSet, path::Path};
    #[test]
    fn canonical_e93_material_keys_match_original_status_silhouettes() {
        for (key, icon) in [
            ("schnee", StatusIcon::Snow),
            ("eis", StatusIcon::Ice),
            ("gletschereis", StatusIcon::Glacier),
            ("blaueis", StatusIcon::BlueIce),
            ("schwarzeis", StatusIcon::BlackIce),
            ("kristalleis", StatusIcon::CrystalIce),
            ("uralt_eis", StatusIcon::AncientIce),
            ("alien_eis", StatusIcon::AlienIce),
        ] {
            assert_eq!(for_material_key(key), Some(icon));
        }
        assert_eq!(for_material_key(""), None);
        assert_eq!(for_material_key("Schnee"), None);
        assert_eq!(for_material_key("unbekannte_sorte"), None);
    }

    #[test]
    fn every_semantic_status_id_has_four_variants_and_all_native_tiers() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ui/svg/status");
        let mut ids = BTreeSet::new();
        for icon in StatusIcon::ALL {
            for variant in [Variant::Color, Variant::Light, Variant::Ink, Variant::Snow] {
                let id = icon.asset_id(variant);
                assert!(ids.insert(id.clone()), "duplicate id: {id}");
                assert!(
                    root.join(format!("{id}.svg")).is_file(),
                    "missing master: {id}"
                );
                for tier in [16, 24, 48, 96] {
                    assert!(
                        root.join(format!("raster/{id}-{tier}.png")).is_file(),
                        "missing size: {id}-{tier}"
                    );
                }
            }
        }
        assert_eq!(ids.len(), 88);
        assert_ne!(StatusIcon::Blizzard.id(), StatusIcon::FreezingRain.id());
        assert_ne!(StatusIcon::Ice.id(), StatusIcon::BlackIce.id());
    }
}
