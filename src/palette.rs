//! E69: gemeinsame Bildsprache, gerichtetes Licht und Kamera-Vorgaben.
//! Keine Spielwerte: diese Größen steuern allein lokale Material-/Lichtdarstellung.

use crate::{
    models::{early::EgoToolMount, registry::ModelSlot},
    planet::grid::PlanetGrid,
    session::{GameState, RoundSetup},
};
use bevy::{
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster},
    math::DVec3,
    post_process::bloom::Bloom,
    prelude::*,
};

pub const SPACE: Color = Color::srgb_u8(0x10, 0x19, 0x2B);
/// Kaltes Eis braucht Reserve für Streiflicht und warme Leuchtsignale.
pub const ICE: Color = Color::srgb_u8(0x78, 0x9C, 0xB8);
pub const ACCENT_TEAL: Color = Color::srgb_u8(0x5F, 0xE3, 0xC8);
pub const AMBIENT: Color = Color::srgb_u8(0x90, 0xA9, 0xD0);
pub const SUN_COLD: Color = Color::srgb_u8(0xD6, 0xE6, 0xFF);
pub const STEEL_DARK: Color = Color::srgb_u8(0x25, 0x37, 0x45);
pub const INSULATION: Color = Color::srgb_u8(0xC2, 0xCD, 0xD1);
pub const RUBBER: Color = Color::srgb_u8(0x23, 0x2C, 0x33);
pub const WARM_LIGHT: Color = Color::srgb_u8(0xFF, 0xC2, 0x81);
pub const SIGNAL_AMBER: Color = Color::srgb_u8(0xFF, 0xAF, 0x39);
pub const TEAM_HOST: Color = Color::srgb_u8(0xE9, 0x8B, 0x50);
pub const TEAM_GUEST: Color = Color::srgb_u8(0xA2, 0x82, 0xDC);

pub const VIEW_FOV_Y_DEG: f32 = 60.0;
pub const SUN_LUX: f32 = 7_500.0;
pub const AMBIENT_FILL: f32 = 145.0;
pub const BLOOM_INTENSITY: f32 = 0.14;

/// Ausschließlich für lokale A/B-Lichtmessungen. Normale Spielsitzungen
/// erhalten immer beide Effekte; keine Regeln, Eingaben oder FX-Events ändern.
pub fn review_effects_enabled() -> bool {
    !std::env::var("EISPLANET_E69_NOFX").is_ok_and(|v| v == "1")
}

pub fn ambient_light() -> GlobalAmbientLight {
    GlobalAmbientLight {
        color: AMBIENT,
        brightness: AMBIENT_FILL,
        ..default()
    }
}

pub fn camera_bloom() -> Bloom {
    Bloom {
        intensity: BLOOM_INTENSITY,
        ..Bloom::NATURAL
    }
}

/// Industrie-Leuchte für Homebase/Innenraum. An die tatsächlichen sichtbaren
/// Lampengehäuse setzen, nicht an die globale Kamera; keine Schattenmap pro Leuchte.
pub fn station_work_lamp() -> PointLight {
    PointLight {
        color: WARM_LIGHT,
        intensity: 10_000.0,
        range: 8.5,
        radius: 0.22,
        shadow_maps_enabled: false,
        ..default()
    }
}

#[derive(Component)]
struct SunKey;

/// Aus dem stabilen ersten Sechseck abgeleitete feste Richtung, nie aus der
/// aktuellen Kameraposition. Host/Gast und spätere Welten erhalten dasselbe
/// Licht unabhängig von Laufweg, Kamerawackler oder Wiederbeitritt.
fn key_direction(grid: &PlanetGrid) -> DVec3 {
    let home = grid
        .ids()
        .find(|&id| grid.neighbors(id).len() == 6)
        .unwrap_or_default();
    let corners = grid.corners(home);
    let up = (corners[0] + corners[1]).normalize();
    let inward = (grid.center(home) - up * up.dot(grid.center(home))).normalize_or_zero();
    let forward = -inward;
    let right = forward.cross(up).normalize_or_zero();
    // Rund 34° Sonnenhöhe, seitlich zum Ausgang; modelliert Kanten statt
    // flächig aus der Kamerarichtung zu beleuchten.
    (up * 0.57 - right * 0.68 - forward * 0.45).normalize_or(up)
}

fn spawn_sun(mut commands: Commands) {
    commands.spawn((
        Name::new("Kaltes Sonnen-Streiflicht"),
        SunKey,
        DirectionalLight {
            color: SUN_COLD,
            illuminance: SUN_LUX,
            shadow_maps_enabled: review_effects_enabled(),
            ..default()
        },
        CascadeShadowConfigBuilder {
            num_cascades: 3,
            minimum_distance: 0.1,
            first_cascade_far_bound: 8.0,
            maximum_distance: 96.0,
            overlap_proportion: 0.25,
        }
        .build(),
        Transform::from_xyz(-4.0, 6.0, 5.0).looking_at(Vec3::ZERO, Vec3::Y),
    ));
}

fn align_sun(grid: Res<PlanetGrid>, mut suns: Query<&mut Transform, With<SunKey>>) {
    let direction = key_direction(&grid).as_vec3();
    for mut sun in &mut suns {
        *sun = Transform::from_translation(direction * 10.0).looking_to(-direction, Vec3::Y);
    }
}

fn align_menu_sun(
    grid: Option<Res<PlanetGrid>>,
    mut suns: Query<&mut Transform, With<SunKey>>,
    mut last: Local<Option<(f64, usize)>>,
) {
    let Some(grid) = grid else {
        return;
    };
    let stamp = (grid.radius(), grid.len());
    if *last == Some(stamp) {
        return;
    }
    *last = Some(stamp);
    let direction = key_direction(&grid).as_vec3();
    for mut sun in &mut suns {
        *sun = Transform::from_translation(direction * 10.).looking_to(-direction, Vec3::Y);
    }
}
/// Die am Kameraauge montierten Egosicht-Modelle sind keine Körper in der
/// Spielwelt. Sie empfangen natürliches Licht, werfen aber keine frei
/// schwebenden Handschuh-/Werkzeug-Schatten auf das Gelände. Die importierte
/// Hierarchie kann nachgeladen werden oder vom Handgriff umgehängt werden;
/// deshalb nur neu hinzugekommene Meshkinder markieren, nicht World-Modelle.
fn suppress_viewmodel_shadows(
    mut commands: Commands,
    slots: Query<(Entity, &ModelSlot, Has<EgoToolMount>)>,
    children: Query<&Children>,
    shadow_casters: Query<(), (With<Mesh3d>, Without<NotShadowCaster>)>,
) {
    for (root, slot, ego_tool) in &slots {
        if ego_tool || matches!(slot.key, "ego_hand_l" | "ego_hand_r") {
            for entity in std::iter::once(root).chain(children.iter_descendants(root)) {
                if shadow_casters.contains(entity) {
                    commands.entity(entity).insert(NotShadowCaster);
                }
            }
        }
    }
}

pub struct LightingPlugin;
impl Plugin for LightingPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(DirectionalLightShadowMap { size: 2048 })
            .add_systems(Startup, spawn_sun)
            .add_systems(RoundSetup, align_sun)
            .add_systems(Update, align_menu_sun.run_if(in_state(GameState::Menu)))
            .add_systems(PostUpdate, suppress_viewmodel_shadows);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_ego_meshes_lose_cast_shadows_including_late_imports() {
        let mut app = App::new();
        app.add_systems(PostUpdate, suppress_viewmodel_shadows);
        let hand = app
            .world_mut()
            .spawn(ModelSlot::new("ego_hand_l", "hand.glb"))
            .id();
        let ego = app
            .world_mut()
            .spawn((EgoToolMount, ModelSlot::new("tool", "tool.glb")))
            .id();
        let world_tool = app
            .world_mut()
            .spawn(ModelSlot::new("tool", "tool.glb"))
            .id();
        let hand_mesh = app
            .world_mut()
            .spawn((Mesh3d::default(), ChildOf(hand)))
            .id();
        let world_mesh = app
            .world_mut()
            .spawn((Mesh3d::default(), ChildOf(world_tool)))
            .id();
        app.update();
        assert!(app.world().entity(hand_mesh).contains::<NotShadowCaster>());
        assert!(!app.world().entity(world_mesh).contains::<NotShadowCaster>());
        let late_tool_mesh = app
            .world_mut()
            .spawn((Mesh3d::default(), ChildOf(ego)))
            .id();
        app.update();
        assert!(
            app.world()
                .entity(late_tool_mesh)
                .contains::<NotShadowCaster>()
        );
        assert!(!app.world().entity(world_mesh).contains::<NotShadowCaster>());
    }

    #[test]
    fn streiflicht_liegt_oberhalb_des_startfeldes_und_bleibt_normalisiert() {
        let grid = PlanetGrid::new(1_000.0, 20_000.0);
        let home = grid
            .ids()
            .find(|&id| grid.neighbors(id).len() == 6)
            .unwrap();
        let up = (grid.corners(home)[0] + grid.corners(home)[1]).normalize();
        let sun = key_direction(&grid);
        assert!(sun.is_finite() && (sun.length() - 1.0).abs() < 1e-8);
        assert!(sun.dot(up) > 0.4 && sun.dot(up) < 0.8);
    }
}
