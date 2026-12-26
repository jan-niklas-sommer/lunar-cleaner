//! Station enamel marks: offline SVG masters, live Lunex-panel controls.
//! No custom render pipeline: semantic buttons, accessible labels and native focus remain intact.
use super::widgets::WidgetKey;
use bevy::{prelude::*, ui_widgets::Button};

pub const TIERS: [u16; 4] = [16, 24, 48, 96];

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
        format!("ui/svg/{}/raster/{}-{tier}.png", self.family, self.key)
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
