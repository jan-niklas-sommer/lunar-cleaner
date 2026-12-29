//! A short column of heated air. Geometry lives in the GLB mouth frame.
//! The caller supplies the visible distance to the local contact plane.
//! No target selection, terrain probes, particles in world space or timers.
use bevy::{
    asset::RenderAssetUsages,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use std::f32::consts::TAU;

#[derive(Resource, Clone)]
struct JetAssets {
    core: Handle<Mesh>,
    glow: Handle<Mesh>,
    warm: Handle<StandardMaterial>,
    halo: Handle<StandardMaterial>,
}

impl FromWorld for JetAssets {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let core = meshes.add(column(false));
        let glow = meshes.add(column(true));
        let mut materials = world.resource_mut::<Assets<StandardMaterial>>();
        let mut unlit = |alpha_mode| {
            materials.add(StandardMaterial {
                unlit: true,
                cull_mode: None,
                double_sided: true,
                alpha_mode,
                ..default()
            })
        };
        Self {
            core,
            glow,
            warm: unlit(AlphaMode::Blend),
            halo: unlit(AlphaMode::Add),
        }
    }
}

/// Radius 1 is the inner lip. Every pair of rings is a continuous surface,
/// with a cool translucent fringe and tapered warm centre. The slight
/// scallops wind around the outlet axis without shifting the ray off it.
fn column(glow: bool) -> Mesh {
    const N: usize = 24;
    let mut positions = Vec::new();
    let mut colors = Vec::new();
    let mut indices = Vec::new();
    let mut layer = |section: &[(f32, f32, [f32; 4])], wave: f32| {
        let base = positions.len();
        for (i, &(z, r, color)) in section.iter().enumerate() {
            for j in 0..N {
                let t = TAU * j as f32 / N as f32;
                let curl = (t * 6. - z * 4.).cos();
                let radius = r * (1. + wave * curl);
                positions.push([radius * t.cos(), radius * t.sin(), -z]);
                let mut tint = color;
                tint[3] *= 1. + wave * 2. * curl;
                colors.push(tint);
                if i > 0 {
                    let a = (base + (i - 1) * N + j) as u16;
                    let b = (base + (i - 1) * N + (j + 1) % N) as u16;
                    let n = N as u16;
                    indices.extend([a, a + n, b, b, a + n, b + n]);
                }
            }
        }
    };
    if glow {
        layer(
            &[
                (0., 0.94, [1.50, 0.28, 0.04, 0.13]),
                (0.18, 1.08, [1.24, 0.32, 0.05, 0.10]),
                (0.64, 1.15, [1.16, 0.48, 0.16, 0.04]),
                (0.84, 1.27, [1.18, 0.40, 0.12, 0.03]),
                (1., 1.44, [0.98, 0.62, 0.44, 0.0]),
            ],
            0.08,
        );
        // A little light spills back into the brass mouth, and dies away
        // across the first third of the column. No decal in the snow.
        layer(
            &[
                (0., 0.22, [2.50, 1.40, 0.35, 0.55]),
                (0., 0.71, [2.10, 0.87, 0.12, 0.38]),
                (0.03, 0.92, [1.74, 0.48, 0.04, 0.24]),
                (0.12, 0.95, [1.62, 0.36, 0.03, 0.12]),
                (0.38, 0.83, [1.42, 0.34, 0.02, 0.0]),
            ],
            0.045,
        );
        layer(
            &[
                (0.62, 0.12, [1.42, 0.34, 0.03, 0.0]),
                (0.78, 0.44, [1.78, 0.55, 0.05, 0.12]),
                (0.90, 0.84, [1.84, 0.69, 0.10, 0.19]),
                (0.96, 1.48, [1.98, 0.48, 0.07, 0.08]),
                (1., 1.98, [1.85, 0.39, 0.04, 0.0]),
            ],
            0.06,
        );
    } else {
        // Several low-opacity shells integrate visually to a soft radial
        // falloff from every angle, even on a white surface in daylight.
        for (r, a, g, b) in [
            (0.98, 0.025, 0.08, 0.01),
            (0.86, 0.054, 0.07, 0.01),
            (0.74, 0.124, 0.09, 0.01),
            (0.62, 0.208, 0.13, 0.01),
            (0.51, 0.243, 0.26, 0.01),
            (0.40, 0.334, 0.53, 0.04),
            (0.28, 0.333, 0.76, 0.11),
            (0.15, 0.282, 0.90, 0.30),
        ] {
            layer(
                &[
                    (0., r, [1.8, g * 1.5, b * 1.8, a]),
                    (0.23, r * 0.93, [1.7, g * 1.25, b, a]),
                    (0.48, r * 0.82, [1.35, g * 1.08, b, a * 0.92]),
                    (0.70, r * 0.72, [1.3, g, b, a * 0.68]),
                    (0.85, r * 0.7, [1.25, g * 0.78, b, a * 0.39]),
                    (0.94, r * 0.82, [1.2, g * 0.69, b, a * 0.18]),
                    (1., r, [1.1, g * 0.57, b, 0.0]),
                ],
                0.04,
            );
        }
    }
    let count = positions.len();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 0., 1.]; count])
    .with_inserted_indices(Indices::U16(indices))
}

pub(super) struct Plume {
    root: Entity,
    glow: Entity,
    lip_radius: f32,
}

impl Plume {
    pub(super) fn spawn(world: &mut World, outlet: Entity, scale: f32) -> Self {
        world.init_resource::<JetAssets>();
        let bank = world.resource::<JetAssets>().clone();
        let root = world
            .spawn((
                Name::new("HeatJet"),
                ChildOf(outlet),
                Transform::IDENTITY,
                Visibility::Hidden,
                Mesh3d(bank.core),
                MeshMaterial3d(bank.warm),
                NotShadowCaster,
            ))
            .id();
        let glow = world
            .spawn((
                Name::new("HeatHalo"),
                ChildOf(root),
                Transform::IDENTITY,
                Mesh3d(bank.glow),
                MeshMaterial3d(bank.halo),
                NotShadowCaster,
            ))
            .id();
        Self {
            root,
            glow,
            lip_radius: 0.04 * scale,
        }
    }

    pub(super) fn connected(&self, world: &World, outlet: Entity) -> bool {
        world.get::<ChildOf>(self.root).map(ChildOf::parent) == Some(outlet)
            && world.get::<ChildOf>(self.glow).map(ChildOf::parent) == Some(self.root)
    }

    pub(super) fn update(
        &self,
        world: &mut World,
        heat: f32,
        time_s: f32,
        distance_m: f32,
    ) -> Result<(), String> {
        let active = heat.is_finite()
            && heat > 0.
            && distance_m.is_finite()
            && distance_m > 0.
            && time_s.is_finite();
        let visibility = if active {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        world
            .get_mut::<Visibility>(self.root)
            .ok_or("Arbeitsroboter: Heizstrahl verloren")?
            .set_if_neq(visibility);
        if !active {
            return Ok(());
        }
        // Only the two shells ripple. Their centre line is always local -Z.
        let pulse = 0.97 + 0.03 * (time_s * 17.).sin();
        let r = self.lip_radius * heat.min(1.).sqrt() * pulse;
        let t = Transform::from_scale(Vec3::new(r, r, distance_m))
            .with_rotation(Quat::from_rotation_z(time_s * 1.65));
        world
            .get_mut::<Transform>(self.root)
            .ok_or("Arbeitsroboter: Strahlachse verloren")?
            .set_if_neq(t);
        world
            .get_mut::<Transform>(self.glow)
            .ok_or("Arbeitsroboter: Lichtsaum verloren")?
            .rotation = Quat::from_rotation_z(-time_s * 2.5);
        Ok(())
    }
}
