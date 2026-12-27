//! E69: gemeinsame Bildsprache, gerichtetes Licht und Kamera-Vorgaben.
//! Keine Spielwerte: diese Größen steuern allein lokale Material-/Lichtdarstellung.

use crate::{
    models::{early::EgoToolMount, registry::ModelSlot},
    planet::grid::PlanetGrid,
    session::{GameState, RoundSetup},
};
use bevy::{
    asset::AssetId,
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

// E226 candidate: original soft daytime art direction. These are local
// visual values, not round rules or a replacement for E126/E127.
// Deliberate A/B: absent in all ordinary sessions until native review.
#[derive(Clone, Copy, Debug)]
pub struct ArtLighting {
    pub sun: Color,
    pub lux: f32,
    pub ambient: Color,
    pub fill: f32,
    pub bloom: f32,
}
pub fn art_lighting(candidate: bool) -> ArtLighting {
    if candidate {
        ArtLighting {
            sun: Color::srgb_u8(0xff, 0xe9, 0xcf),
            lux: 8_100.,
            ambient: Color::srgb_u8(0xb1, 0xd1, 0xf6),
            fill: 195.,
            bloom: 0.105,
        }
    } else {
        ArtLighting {
            sun: SUN_COLD,
            lux: SUN_LUX,
            ambient: AMBIENT,
            fill: AMBIENT_FILL,
            bloom: BLOOM_INTENSITY,
        }
    }
}
/// Immutable per-process candidate switch, only in a native E226 review.
/// Never consumes a save/host preference or toggles midway through a frame.
pub fn e226_preview_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var_os("EISPLANET_REVIEW_PNG").is_some()
            && std::env::var("EISPLANET_REVIEW_CASE").is_ok_and(|s| s.starts_with("art:"))
            && std::env::var("EISPLANET_E226_ART").is_ok_and(|s| s == "1")
    })
}
pub fn e226_weight() -> f32 {
    if e226_preview_enabled() { 1. } else { 0. }
}
/// Kleine diffuse Lesbarkeitsreserve der Kamera-Griffmodelle. Kein
/// zusätzliches Weltlicht, kein neues Schattenatlas und keine globale
/// Aufhellung. Obergrenze in linearen HDR-Materialwerten, weit unter 1.
const EGO_FILL: f32 = 0.24;
const EGO_FILL_CAP: f32 = 0.065;

fn viewmodel_fill_enabled() -> bool {
    !(std::env::var_os("EISPLANET_REVIEW_PNG").is_some()
        && std::env::var("EISPLANET_E69_NO_VIEW_FILL").is_ok_and(|v| v == "1"))
}

/// Ausschließlich für lokale A/B-Lichtmessungen. Normale Spielsitzungen
/// erhalten immer beide Effekte; keine Regeln, Eingaben oder FX-Events ändern.
pub fn review_effects_enabled() -> bool {
    !std::env::var("EISPLANET_E69_NOFX").is_ok_and(|v| v == "1")
}

pub fn ambient_light() -> GlobalAmbientLight {
    let art = art_lighting(e226_preview_enabled());
    GlobalAmbientLight {
        color: art.ambient,
        brightness: art.fill,
        ..default()
    }
}

pub fn camera_bloom() -> Bloom {
    Bloom {
        intensity: art_lighting(e226_preview_enabled()).bloom,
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
pub(crate) struct SunKey;

/// Aus dem stabilen ersten Sechseck abgeleitete feste Richtung, nie aus der
/// aktuellen Kameraposition. Host/Gast und spätere Welten erhalten dasselbe
/// Licht unabhängig von Laufweg, Kamerawackler oder Wiederbeitritt.
fn key_direction(grid: &PlanetGrid) -> DVec3 {
    key_direction_for_art(grid, e226_preview_enabled())
}
fn key_direction_for_art(grid: &PlanetGrid, candidate: bool) -> DVec3 {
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
    if candidate {
        // Higher but still directional daylight; same world-fixed azimuth.
        // Existing cascade count, shadow map, and warm station lights stay.
        let tangent = (-right * 0.68 - forward * 0.45).normalize_or_zero();
        (up * 48_f64.to_radians().sin() + tangent * 48_f64.to_radians().cos()).normalize_or(up)
    } else {
        (up * 0.57 - right * 0.68 - forward * 0.45).normalize_or(up)
    }
}

fn spawn_sun(mut commands: Commands) {
    let art = art_lighting(e226_preview_enabled());
    commands.spawn((
        Name::new("Kaltes Sonnen-Streiflicht"),
        SunKey,
        DirectionalLight {
            color: art.sun,
            illuminance: art.lux,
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

/// The one existing SunKey consumes E126's agreed planet-body vector.
/// Keep the existing cascade, shadow settings, render layers and entity.
/// No other DirectionalLight or PointLight is created or modified.
pub(crate) fn apply_campaign_light(
    sample: &crate::studio::sky::SkyLightSample,
    sun: &mut DirectionalLight,
    transform: &mut Transform,
    ambient: &mut GlobalAmbientLight,
) {
    let dir = sample.direction_to_sun.normalize_or(Vec3::Y);
    // Bevy looking_to's normal up axis is singular at an exact pole sun.
    let up = if dir.dot(Vec3::Y).abs() > 0.99 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    *transform = Transform::from_translation(dir * 10.).looking_to(-dir, up);
    sun.color = Color::LinearRgba(sample.sun_color);
    sun.illuminance = SUN_LUX * sample.sun_multiplier;
    ambient.color = Color::LinearRgba(sample.ambient_color);
    ambient.brightness = AMBIENT_FILL * sample.ambient_multiplier;
}
/// Release only the dynamic fields we own. Existing graphic-quality shadow
/// policy and the sole sun entity remain untouched.
pub(crate) fn restore_campaign_light(
    grid: Option<&PlanetGrid>,
    sun: &mut DirectionalLight,
    transform: &mut Transform,
    ambient: &mut GlobalAmbientLight,
) {
    let art = art_lighting(e226_preview_enabled());
    sun.color = art.sun;
    sun.illuminance = art.lux;
    ambient.color = art.ambient;
    ambient.brightness = art.fill;
    if let Some(grid) = grid {
        let d = key_direction(grid).as_vec3();
        *transform = Transform::from_translation(d * 10.).looking_to(-d, Vec3::Y);
    }
}
/// Future real station fixture adapter. There is not yet a uniquely tagged
/// production HomeBase lamp, so never tint unrelated tool/machine FX lights.
pub fn station_work_lamp_at_daylight(
    sample: &crate::planet::daylight::CampaignDaylight,
) -> PointLight {
    let mut lamp = station_work_lamp();
    lamp.intensity *= sample.station_factor;
    lamp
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

/// Nur für die eigene Augen-/Handdarstellung eine Material-Lesbarkeitsreserve
/// approximieren. Das normale PBR-Material (Albedo, Rauheit, Metallanteil,
/// Normale, reale warme/kalte Beleuchtung und empfangene Schatten) bleibt.
/// Die schwache, albedoproportionale Grundhelligkeit ist *kein* Licht in
/// der Welt, sondern eine begrenzte Lesbarkeitsuntergrenze wie indirektes
/// reflektiertes Licht innerhalb des Anzugs. Nicht unlit, nicht weiß, nicht
/// als sichtbarer Scheinwerfer. Vorhandene Emissionen/Funktionslicht und
/// transparente/strukturierte Materialien werden absichtlich nicht verändert.
fn filled_viewmodel_material(source: &StandardMaterial) -> Option<StandardMaterial> {
    if source.unlit
        || !matches!(source.alpha_mode, AlphaMode::Opaque)
        || source.base_color_texture.is_some()
        || source.emissive_texture.is_some()
        || source.emissive.red != 0.0
        || source.emissive.green != 0.0
        || source.emissive.blue != 0.0
    {
        return None;
    }
    let base = source.base_color.to_linear();
    let diffuse = EGO_FILL * (1.0 - 0.25 * source.metallic.clamp(0.0, 1.0));
    let channel = |value: f32| (value * diffuse).clamp(0.0, EGO_FILL_CAP);
    let mut variant = source.clone();
    variant.emissive = LinearRgba::rgb(channel(base.red), channel(base.green), channel(base.blue));
    // Die begrenzte visuelle Reserve unterliegt keinem Exposure-Sprung.
    variant.emissive_exposure_weight = 0.0;
    Some(variant)
}

#[derive(Resource, Default)]
struct ViewmodelFillCache(
    std::collections::HashMap<AssetId<StandardMaterial>, Handle<StandardMaterial>>,
);

/// Hält fest, welches Handle bereits geprüft wurde. Ein späterer GLB-Import
/// oder eine neue Materialbindung wird neu geprüft. Keine Kopie einer Kopie.
#[derive(Component)]
struct ViewmodelFillChecked(AssetId<StandardMaterial>);

fn fill_viewmodels(
    mut commands: Commands,
    slots: Query<(Entity, &ModelSlot, Has<EgoToolMount>)>,
    children: Query<&Children>,
    meshes: Query<
        (
            &MeshMaterial3d<StandardMaterial>,
            Option<&ViewmodelFillChecked>,
        ),
        With<Mesh3d>,
    >,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut cache: ResMut<ViewmodelFillCache>,
) {
    if !viewmodel_fill_enabled() {
        return;
    }
    for (root, slot, ego_tool) in &slots {
        if !ego_tool && !matches!(slot.key, "ego_hand_l" | "ego_hand_r") {
            continue;
        }
        for entity in std::iter::once(root).chain(children.iter_descendants(root)) {
            let Ok((handle, checked)) = meshes.get(entity) else {
                continue;
            };
            let source_id = handle.0.id();
            if checked.is_some_and(|c| c.0 == source_id) {
                continue;
            }
            let variant = if let Some(cached) = cache.0.get(&source_id) {
                Some(cached.clone())
            } else {
                // Shared GLB assets never mutate: partner, preview, fallback
                // and world-view handles remain exactly as authored.
                let Some(source) = materials.get(source_id) else {
                    continue;
                };
                if let Some(filled) = filled_viewmodel_material(source) {
                    let h = materials.add(filled);
                    cache.0.insert(source_id, h.clone());
                    Some(h)
                } else {
                    None
                }
            };
            if let Some(variant) = variant {
                commands
                    .entity(entity)
                    .insert((ViewmodelFillChecked(variant.id()), MeshMaterial3d(variant)));
            } else {
                commands
                    .entity(entity)
                    .insert(ViewmodelFillChecked(source_id));
            }
        }
    }
}

/// E191 graphical profiles control the existing sun only; do not install a
/// competing directional light or alter the authoritative world geometry.
fn apply_shadow_profile(
    prefs: Option<Res<crate::preferences::Preferences>>,
    mut atlas: ResMut<DirectionalLightShadowMap>,
    mut suns: Query<&mut DirectionalLight, With<SunKey>>,
) {
    let Some(prefs) = prefs else { return };
    let graphics = prefs.graphics;
    let enabled = graphics.shadows_enabled() && review_effects_enabled();
    let size = graphics.shadow_map_px() as usize;
    if atlas.size != size {
        atlas.size = size;
    }
    for mut light in &mut suns {
        if light.shadow_maps_enabled != enabled {
            light.shadow_maps_enabled = enabled;
        }
    }
}
pub struct LightingPlugin;
impl Plugin for LightingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ViewmodelFillCache>()
            .insert_resource(DirectionalLightShadowMap { size: 2048 })
            .add_systems(Startup, spawn_sun)
            .add_systems(Update, apply_shadow_profile)
            .add_systems(RoundSetup, align_sun)
            .add_systems(Update, align_menu_sun.run_if(in_state(GameState::Menu)))
            .add_systems(PostUpdate, suppress_viewmodel_shadows)
            .add_systems(
                PostUpdate,
                fill_viewmodels.run_if(in_state(GameState::Playing)),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_profiles_drive_the_original_sun_not_an_extra_light() {
        use crate::{
            preferences::Preferences,
            studio::display::{Graphics, Profile},
        };
        let mut a = App::new();
        a.insert_resource(DirectionalLightShadowMap { size: 2048 });
        let mut p = Preferences::default();
        p.graphics = Graphics::profile(Profile::Performance).unwrap();
        a.insert_resource(p);
        a.add_systems(Update, apply_shadow_profile);
        let sun = a
            .world_mut()
            .spawn((
                SunKey,
                DirectionalLight {
                    shadow_maps_enabled: true,
                    ..default()
                },
            ))
            .id();
        a.update();
        assert_eq!(a.world().resource::<DirectionalLightShadowMap>().size, 512);
        assert!(
            !a.world()
                .get::<DirectionalLight>(sun)
                .unwrap()
                .shadow_maps_enabled
        );
        a.world_mut().resource_mut::<Preferences>().graphics =
            Graphics::profile(Profile::Quality).unwrap();
        a.update();
        assert_eq!(a.world().resource::<DirectionalLightShadowMap>().size, 2048);
        assert_eq!(
            a.world()
                .get::<DirectionalLight>(sun)
                .unwrap()
                .shadow_maps_enabled,
            review_effects_enabled()
        );
    }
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
    fn bounded_ego_fill_preserves_pbr_and_never_touches_emissive_or_transparent_art() {
        let glove = StandardMaterial {
            base_color: Color::linear_rgb(0.032, 0.046, 0.054),
            metallic: 0.15,
            perceptual_roughness: 0.86,
            ..default()
        };
        let filled = filled_viewmodel_material(&glove).unwrap();
        assert_eq!(filled.base_color, glove.base_color);
        assert_eq!(filled.metallic, glove.metallic);
        assert_eq!(filled.perceptual_roughness, glove.perceptual_roughness);
        assert_eq!(glove.emissive, LinearRgba::BLACK);
        assert!(filled.emissive.blue > filled.emissive.red && filled.emissive.red > 0.0);
        let white = filled_viewmodel_material(&StandardMaterial::default()).unwrap();
        assert!(white.emissive.red <= EGO_FILL_CAP && white.emissive.green <= EGO_FILL_CAP);
        for source in [
            StandardMaterial {
                emissive: LinearRgba::rgb(3.0, 0.4, 0.2),
                ..default()
            },
            StandardMaterial {
                unlit: true,
                ..default()
            },
            StandardMaterial {
                alpha_mode: AlphaMode::Blend,
                ..default()
            },
            StandardMaterial {
                base_color_texture: Some(Handle::default()),
                ..default()
            },
        ] {
            assert!(filled_viewmodel_material(&source).is_none());
        }
    }

    #[test]
    fn ego_fill_is_cached_and_original_world_material_stays_untouched() {
        let mut app = App::new();
        app.init_resource::<Assets<StandardMaterial>>()
            .init_resource::<ViewmodelFillCache>()
            .add_systems(PostUpdate, fill_viewmodels);
        let original = app
            .world_mut()
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::srgb(0.17, 0.24, 0.31),
                ..default()
            });
        let hand = app
            .world_mut()
            .spawn(ModelSlot::new("ego_hand_l", "hand.glb"))
            .id();
        let ego = app
            .world_mut()
            .spawn((EgoToolMount, ModelSlot::new("tool", "tool.glb")))
            .id();
        let world = app
            .world_mut()
            .spawn(ModelSlot::new("tool", "tool.glb"))
            .id();
        let hand_mesh = app
            .world_mut()
            .spawn((
                Mesh3d::default(),
                MeshMaterial3d(original.clone()),
                ChildOf(hand),
            ))
            .id();
        let world_mesh = app
            .world_mut()
            .spawn((
                Mesh3d::default(),
                MeshMaterial3d(original.clone()),
                ChildOf(world),
            ))
            .id();
        app.update();
        let hand_handle = app
            .world()
            .entity(hand_mesh)
            .get::<MeshMaterial3d<StandardMaterial>>()
            .unwrap()
            .0
            .clone();
        let world_handle = &app
            .world()
            .entity(world_mesh)
            .get::<MeshMaterial3d<StandardMaterial>>()
            .unwrap()
            .0;
        assert_ne!(hand_handle, original);
        assert_eq!(world_handle, &original);
        assert_eq!(
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(original.id())
                .unwrap()
                .emissive,
            LinearRgba::BLACK
        );
        let late = app
            .world_mut()
            .spawn((
                Mesh3d::default(),
                MeshMaterial3d(original.clone()),
                ChildOf(ego),
            ))
            .id();
        app.update();
        assert_eq!(
            app.world()
                .entity(late)
                .get::<MeshMaterial3d<StandardMaterial>>()
                .unwrap()
                .0,
            hand_handle
        );
        assert_eq!(app.world().resource::<ViewmodelFillCache>().0.len(), 1);
    }

    #[test]
    fn e226_direction_changes_elevation_not_world_anchor_azimuth() {
        let grid = PlanetGrid::new(1_000., 20_000.);
        let home = grid
            .ids()
            .find(|&id| grid.neighbors(id).len() == 6)
            .unwrap();
        let up = (grid.corners(home)[0] + grid.corners(home)[1]).normalize();
        let old = key_direction_for_art(&grid, false);
        let new = key_direction_for_art(&grid, true);
        let tangent = |sun: DVec3| (sun - up * up.dot(sun)).normalize();
        assert!(old.dot(up) < new.dot(up));
        assert!((new.dot(up).asin().to_degrees() - 48.).abs() < 1e-8);
        assert!(tangent(old).dot(tangent(new)) > 1. - 1e-8);
        let a = art_lighting(true);
        assert!(a.fill > AMBIENT_FILL && a.fill <= 210.);
        assert!(a.lux <= 8500. && a.bloom <= BLOOM_INTENSITY);
        assert_eq!(art_lighting(false).sun, SUN_COLD);
    }

    #[test]
    fn streiflicht_liegt_oberhalb_des_startfeldes_und_bleibt_normalisiert() {
        let grid = PlanetGrid::new(1_000.0, 20_000.0);
        let home = grid
            .ids()
            .find(|&id| grid.neighbors(id).len() == 6)
            .unwrap();
        let up = (grid.corners(home)[0] + grid.corners(home)[1]).normalize();
        let sun = key_direction_for_art(&grid, false);
        assert!(sun.is_finite() && (sun.length() - 1.0).abs() < 1e-8);
        assert!(sun.dot(up) > 0.4 && sun.dot(up) < 0.8);
    }
}
