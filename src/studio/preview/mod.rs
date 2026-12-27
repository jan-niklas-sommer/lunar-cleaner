//! Local studio-viewer primitives. No game camera ownership, registry or simulation.
use bevy::{
    asset::RenderAssetUsages,
    prelude::*,
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};
use serde::Deserialize;
use std::path::{Component, Path};

#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Model,
    Nature,
    Trim,
    Wear,
}
#[derive(Deserialize, Debug, Clone)]
pub struct Item {
    pub id: String,
    pub title: String,
    pub kind: Kind,
    pub source: String,
    pub lod: Option<String>,
    pub note: String,
}
#[derive(Deserialize, Debug)]
pub struct Catalog {
    pub schema_version: u32,
    pub items: Vec<Item>,
}
pub fn safe_asset_relative(s: &str) -> bool {
    let p = Path::new(s);
    !s.is_empty()
        && !s.contains('\\')
        && !s.contains(':')
        && p.components().all(|c| matches!(c, Component::Normal(_)))
}
impl Catalog {
    pub fn load(root: &Path) -> Result<Self, String> {
        let p = root.join("studio/e175/catalog.toml");
        let text = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        let c: Self = toml::from_str(&text).map_err(|e| e.to_string())?;
        if c.schema_version != 1 || c.items.is_empty() {
            return Err("Unsupported/empty studio catalog".into());
        }
        for item in &c.items {
            if item.id.is_empty()
                || c.items.iter().filter(|v| v.id == item.id).count() != 1
                || !safe_asset_relative(&item.source)
                || item.lod.as_deref().is_some_and(|p| !safe_asset_relative(p))
            {
                return Err(format!("Invalid or duplicate studio item {}", item.id));
            }
        }
        Ok(c)
    }
}
impl Item {
    pub fn selected_path(&self, coarse: bool) -> &str {
        if coarse {
            self.lod.as_deref().unwrap_or(&self.source)
        } else {
            &self.source
        }
    }
    pub fn check(&self, root: &Path, coarse: bool) -> Result<(), String> {
        let mut files = Vec::new();
        match self.kind {
            Kind::Model | Kind::Wear => files.push(self.selected_path(coarse).to_owned()),
            Kind::Trim => files.extend(
                ["base_color.png", "normal.png", "orm.png"].map(|v| format!("{}/{v}", self.source)),
            ),
            Kind::Nature => {}
        }
        for f in files {
            if !safe_asset_relative(&f) || !root.join(&f).is_file() {
                return Err(format!("{}: Asset fehlt: {f}", self.id));
            }
        }
        Ok(())
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewPreset {
    Front,
    Rear,
    Side,
    Under,
    ThreeQuarter,
}
impl ViewPreset {
    pub fn angles(self) -> (f32, f32) {
        match self {
            Self::Front => (std::f32::consts::PI, 0.12),
            Self::Rear => (0., 0.12),
            Self::Side => (std::f32::consts::FRAC_PI_2, 0.13),
            Self::Under => (0.62, -1.05),
            Self::ThreeQuarter => (-2.27, 0.40),
        }
    }
}
/// Orbit camera independent of input focus/window ownership. Caller may retain
/// a copy of the previous Transform when embedding in a photo-mode adapter.
#[derive(Clone, Copy, Debug)]
pub struct Orbit {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub radius: f32,
    pub distance: f32,
}
impl Default for Orbit {
    fn default() -> Self {
        Self {
            target: Vec3::ZERO,
            yaw: -2.27,
            pitch: 0.40,
            radius: 1.,
            distance: 3.,
        }
    }
}
impl Orbit {
    pub fn fit(&mut self, lo: Vec3, hi: Vec3) {
        self.target = (lo + hi) * 0.5;
        self.radius = ((hi - lo).length() * 0.5).max(0.01);
        self.distance = self.radius * 2.7;
    }
    pub fn preset(&mut self, p: ViewPreset) {
        (self.yaw, self.pitch) = p.angles();
    }
    pub fn rotate(&mut self, delta: Vec2) {
        self.yaw = (self.yaw - delta.x * 0.006).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + delta.y * 0.006).clamp(-1.48, 1.48);
    }
    pub fn zoom(&mut self, step: f32) {
        self.distance =
            (self.distance * (-step * 0.13).exp()).clamp(self.radius * 0.14, self.radius * 12.);
    }
    pub fn pan(&mut self, delta: Vec2) {
        let t = self.transform();
        let right = t.rotation * Vec3::X;
        let up = t.rotation * Vec3::Y;
        self.target += (-right * delta.x + up * delta.y) * self.distance * 0.0014;
    }
    pub fn transform(self) -> Transform {
        let d = Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        );
        Transform::from_translation(self.target + d * self.distance)
            .looking_at(self.target, Vec3::Y)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    Beauty,
    Base,
    Normal,
    Occlusion,
    Roughness,
    Metallic,
    Emission,
    WearR,
    WearG,
    WearB,
    WearA,
}
impl Channel {
    pub const MODEL: [Self; 7] = [
        Self::Beauty,
        Self::Base,
        Self::Normal,
        Self::Occlusion,
        Self::Roughness,
        Self::Metallic,
        Self::Emission,
    ];
    pub const WEAR: [Self; 4] = [Self::WearR, Self::WearG, Self::WearB, Self::WearA];
    pub fn label(self) -> &'static str {
        match self {
            Self::Beauty => "PBR / Beauty",
            Self::Base => "Base Color",
            Self::Normal => "Normal RGB",
            Self::Occlusion => "AO / R",
            Self::Roughness => "Roughness / G",
            Self::Metallic => "Metallic / B",
            Self::Emission => "Emission",
            Self::WearR => "Wear / R",
            Self::WearG => "Wear / G",
            Self::WearB => "Wear / B",
            Self::WearA => "Wear / A",
        }
    }
}
/// Extract exact linear RGBA8 data to an opaque RGB monochrome image.
/// This is an inspection copy of the selected channel, never a game texture.
pub fn channel_pixels(src: &[u8], component: usize) -> Option<Vec<u8>> {
    if component > 3 || src.len() % 4 != 0 {
        return None;
    }
    Some(
        src.chunks_exact(4)
            .flat_map(|p| [p[component], p[component], p[component], 255])
            .collect(),
    )
}
pub fn scalar_image(src: &Image, component: usize) -> Option<Image> {
    let d = &src.texture_descriptor;
    if !matches!(
        d.format,
        TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb
    ) {
        return None;
    }
    let bytes = (d.size.width as usize) * (d.size.height as usize) * 4;
    let data = channel_pixels(src.data.as_ref()?.get(..bytes)?, component)?;
    Some(Image::new(
        Extent3d {
            width: d.size.width,
            height: d.size.height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn orbit_fits_and_never_hits_poles() {
        let mut o = Orbit::default();
        o.fit(Vec3::new(-1., 0., -2.), Vec3::new(1., 2., 2.));
        assert_eq!(o.target, Vec3::Y);
        o.rotate(Vec2::new(10000., 10000.));
        assert!(o.pitch < 1.5 && o.transform().translation.is_finite());
        for _ in 0..100 {
            o.zoom(10.)
        }
        assert!(o.distance >= o.radius * 0.14);
        let before = o.target;
        o.pan(Vec2::new(100., 40.));
        assert!(before.distance(o.target) > 0.);
        o.preset(ViewPreset::Under);
        assert!(o.transform().translation.y < o.target.y)
    }
    #[test]
    fn catalog_and_compatible_lod_paths() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let c = Catalog::load(&root).unwrap();
        assert_eq!(c.items.len(), 11);
        for i in &c.items {
            i.check(&root, false).unwrap();
            i.check(&root, true).unwrap();
        }
        assert!(!safe_asset_relative("../untrusted.glb"));
        assert!(!safe_asset_relative("C:/tmp/file.glb"));
        let vehicle = c.items.iter().find(|i| i.id == "vehicle-g").unwrap();
        assert_ne!(vehicle.selected_path(false), vehicle.selected_path(true));
    }
    #[test]
    fn scalar_channels_keep_alpha_data_not_opacity() {
        let p = [11, 71, 131, 191];
        assert_eq!(channel_pixels(&p, 3).unwrap(), [191, 191, 191, 255]);
        assert_eq!(channel_pixels(&p, 1).unwrap(), [71, 71, 71, 255]);
        assert!(channel_pixels(&[1, 2], 0).is_none());
    }
}
