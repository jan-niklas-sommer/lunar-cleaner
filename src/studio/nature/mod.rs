//! E168 - compositional recipes reusing the authoritative E92 manifest.
//! No world-spawning plugin, global registry, LODs, thaw checks, or simulation.
use bevy::prelude::*;
use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

#[derive(Deserialize, Debug)]
pub struct Groups {
    pub schema_version: u32,
    pub groups: Vec<Group>,
    roles: Vec<Role>,
}
#[derive(Deserialize, Debug)]
pub struct Group {
    pub id: String,
    pub title: String,
    pub extent: [f32; 2],
    pub palette_weights: [u32; 3],
    slots: Vec<Slot>,
}
#[derive(Deserialize, Debug)]
struct Role {
    key: String,
    models: Vec<String>,
    weights: Vec<u32>,
    scale: [f32; 2],
}
#[derive(Deserialize, Debug)]
struct Slot {
    role: String,
    xz: [f32; 2],
}
#[derive(Deserialize, Debug)]
struct Catalog {
    models: Vec<ModelEntry>,
}
#[derive(Deserialize, Debug)]
struct ModelEntry {
    key: String,
    kind: String,
    path: String,
    ground_anchor: String,
    height_m: f32,
    footprint_radius_m: f32,
    triangles: u32,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Palette {
    #[default]
    Native,
    Spring,
    Sage,
}
impl Palette {
    /// RGB multipliers in linear space; mask alpha and texture handles untouched.
    pub fn foliage_multiplier(self) -> [f32; 3] {
        match self {
            Self::Native => [1., 1., 1.],
            Self::Spring => [1.18, 1.16, 0.84],
            Self::Sage => [0.87, 1.10, 1.14],
        }
    }
}
/// A visual request: use the existing registry or spawn the existing GLB path.
/// Translation in tangent-plane metres; y placement supplied by the caller.
#[derive(Clone, Debug)]
pub struct Instance {
    pub key: String,
    pub path: String,
    pub anchor: String,
    pub kind: String,
    pub offset_xz: Vec2,
    pub scale: f32,
    pub yaw_rad: f32,
    pub canopy_radius_m: f32,
    pub height_m: f32,
    pub triangles: u32,
    pub palette: Palette,
}
impl Instance {
    pub fn transform_on_surface(&self, ground: Vec3, local_up: Vec3) -> Transform {
        let up = local_up.normalize_or_zero();
        let up = if up.length_squared() < 0.5 {
            Vec3::Y
        } else {
            up
        };
        Transform::from_translation(ground)
            .with_rotation(
                Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(self.yaw_rad),
            )
            .with_scale(Vec3::splat(self.scale))
    }
}
pub struct NatureLibrary {
    pub recipes: Groups,
    models: BTreeMap<String, ModelEntry>,
}
fn fail(message: impl Into<String>) -> Result<NatureLibrary, String> {
    Err(message.into())
}
impl NatureLibrary {
    pub fn load(asset_root: &Path) -> Result<Self, String> {
        let read = |path: &str| {
            std::fs::read_to_string(asset_root.join(path)).map_err(|e| format!("{path}: {e}"))
        };
        let recipes: Groups =
            toml::from_str(&read("studio/nature/groups.toml")?).map_err(|e| e.to_string())?;
        let source: Catalog =
            toml::from_str(&read("nature/manifest.toml")?).map_err(|e| e.to_string())?;
        let mut models = BTreeMap::new();
        for m in source.models {
            let key = m.key.clone();
            if models.insert(key.clone(), m).is_some() {
                return fail(format!("Duplicate E92 identity: {key}"));
            }
        }
        if recipes.schema_version != 1 || recipes.groups.is_empty() || recipes.roles.is_empty() {
            return fail("Unsupported/empty E168 recipes");
        }
        for r in &recipes.roles {
            if r.models.is_empty()
                || r.models.len() != r.weights.len()
                || r.weights.iter().any(|&v| v == 0)
                || r.weights.iter().map(|&v| u64::from(v)).sum::<u64>() > u32::MAX as u64
                || !r.scale.iter().all(|v| v.is_finite() && *v > 0.)
                || r.scale[0] > r.scale[1]
                || recipes.roles.iter().filter(|x| x.key == r.key).count() != 1
            {
                return fail(format!("Invalid role {}", r.key));
            }
            for key in &r.models {
                let Some(m) = models.get(key) else {
                    return fail(format!("Missing E92 model {key}"));
                };
                if m.ground_anchor != "Ground"
                    || !m.path.starts_with("nature/models/")
                    || !asset_root.join(&m.path).is_file()
                    || !m.height_m.is_finite()
                    || m.height_m <= 0.
                    || !m.footprint_radius_m.is_finite()
                    || m.footprint_radius_m <= 0.
                    || m.triangles == 0
                {
                    return fail(format!("Invalid source model {key}: {}", m.path));
                }
            }
        }
        for g in &recipes.groups {
            if g.slots.is_empty()
                || g.palette_weights.iter().map(|&w| u64::from(w)).sum::<u64>() == 0
                || g.palette_weights.iter().map(|&w| u64::from(w)).sum::<u64>() > u32::MAX as u64
                || !g.extent.iter().all(|v| v.is_finite() && *v > 0.)
                || recipes.groups.iter().filter(|x| x.id == g.id).count() != 1
            {
                return fail(format!("Invalid group {}", g.id));
            }
            for s in &g.slots {
                if !recipes.roles.iter().any(|r| r.key == s.role)
                    || !s
                        .xz
                        .iter()
                        .zip(g.extent)
                        .all(|(v, max)| v.is_finite() && v.abs() < max)
                {
                    return fail(format!("Invalid placement in {}", g.id));
                }
            }
        }
        Ok(Self { recipes, models })
    }
    /// Weighted choice and yaw are deterministic per group, seed and slot index,
    /// independent of iteration order of other groups. Anchor positions are authored.
    pub fn instances(&self, group_id: &str, seed: u64) -> Result<Vec<Instance>, String> {
        let g = self
            .recipes
            .groups
            .iter()
            .find(|g| g.id == group_id)
            .ok_or_else(|| format!("Unknown nature group {group_id}"))?;
        let mut state = group_id.bytes().fold(seed, |h, b| {
            h.wrapping_mul(6364136223846793005).wrapping_add(b as u64)
        });
        Ok(g.slots
            .iter()
            .map(|s| {
                let role = self
                    .recipes
                    .roles
                    .iter()
                    .find(|r| r.key == s.role)
                    .expect("validated role");
                let k = pick(&role.weights, &mut state);
                let scale = role.scale[0] + unit(&mut state) * (role.scale[1] - role.scale[0]);
                let yaw_rad = unit(&mut state) * std::f32::consts::TAU;
                let palette = [Palette::Native, Palette::Spring, Palette::Sage]
                    [pick(&g.palette_weights, &mut state)];
                let m = &self.models[&role.models[k]];
                Instance {
                    key: m.key.clone(),
                    path: m.path.clone(),
                    anchor: m.ground_anchor.clone(),
                    kind: m.kind.clone(),
                    offset_xz: Vec2::from_array(s.xz),
                    scale,
                    yaw_rad,
                    canopy_radius_m: m.footprint_radius_m * scale,
                    height_m: m.height_m * scale,
                    triangles: m.triangles,
                    palette,
                }
            })
            .collect())
    }
}
fn random(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E3779B97F4A7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
    z ^ (z >> 31)
}
fn unit(state: &mut u64) -> f32 {
    ((random(state) >> 40) as f32) * (1. / 16777216.)
}
fn pick(weights: &[u32], state: &mut u64) -> usize {
    let n = weights.iter().map(|&x| u64::from(x)).sum::<u64>();
    let mut random_choice = random(state) % n;
    for (i, &w) in weights.iter().enumerate() {
        if random_choice < u64::from(w) {
            return i;
        }
        random_choice -= u64::from(w);
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recipes_reuse_catalog_and_are_deterministic() {
        let lib = NatureLibrary::load(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .as_path(),
        )
        .unwrap();
        assert_eq!(lib.recipes.groups.len(), 2);
        for g in &lib.recipes.groups {
            let a = lib.instances(&g.id, 168).unwrap();
            let b = lib.instances(&g.id, 168).unwrap();
            let c = lib.instances(&g.id, 169).unwrap();
            assert!(a.len() >= 25);
            assert!(a.iter().zip(&b).all(|(a, b)| a.key == b.key
                && a.offset_xz == b.offset_xz
                && a.scale.to_bits() == b.scale.to_bits()
                && a.palette == b.palette));
            assert!(
                a.iter()
                    .zip(&c)
                    .any(|(a, b)| a.key != b.key || a.scale != b.scale)
            );
            for i in 0..a.len() {
                for j in i + 1..a.len() {
                    let x = &a[i];
                    let y = &a[j];
                    assert!(x.offset_xz.distance(y.offset_xz) > 0.45);
                    if x.kind == "tree" && y.kind == "tree" {
                        assert!(
                            x.offset_xz.distance(y.offset_xz)
                                > 0.55 * (x.canopy_radius_m + y.canopy_radius_m)
                        );
                    }
                }
            }
        }
        assert!(lib.instances("unknown", 0).is_err());
    }
    #[test]
    fn stable_spacing_covers_all_weighted_alternatives() {
        let lib = NatureLibrary::load(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .as_path(),
        )
        .unwrap();
        for g in &lib.recipes.groups {
            let footprint = |s: &Slot| {
                let r = lib.recipes.roles.iter().find(|r| r.key == s.role).unwrap();
                r.models
                    .iter()
                    .map(|k| {
                        let m = &lib.models[k];
                        // Trunk contact is different from the broader canopy.
                        // This is a conservative authored arrangement check, not terrain collision.
                        r.scale[1] * m.footprint_radius_m * if m.kind == "tree" { 0.20 } else { 1. }
                    })
                    .fold(0., f32::max)
            };
            for i in 0..g.slots.len() {
                for j in i + 1..g.slots.len() {
                    let a = &g.slots[i];
                    let b = &g.slots[j];
                    let d = Vec2::from_array(a.xz).distance(Vec2::from_array(b.xz));
                    assert!(
                        d >= 0.92 * (footprint(a) + footprint(b)),
                        "{} slots {} and {} conflict",
                        g.id,
                        i,
                        j
                    );
                }
            }
        }
    }
    #[test]
    fn up_axis_tracks_planet_normal() {
        let lib = NatureLibrary::load(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .as_path(),
        )
        .unwrap();
        let first = &lib.instances("forest_clearing", 1).unwrap()[0];
        let normal = Vec3::new(0.3, 0.8, 0.4).normalize();
        let p = Vec3::new(11., 16., 7.);
        let t = first.transform_on_surface(p, normal);
        assert!(t.translation.distance(p) < 0.0001);
        assert!((t.rotation * Vec3::Y).dot(normal) > 0.99999);
    }
}
