//! Render-only drape over the existing E200 GLB. The fine samples reference
//! FrostSurface; no thickness, heat budget, collider or timing is simulated.
//! The close-up example can continue the same mesh into its backdrop. In the
//! regular world the small object-only sheet sits over the E245 snow shell.
use super::Site;
use crate::{
    preview_streaming_mesh::{LocalFrame, SurfaceMeshData, SurfaceVertex},
    terrain::ForestTerrain,
    thaw::{FINE_FACE_RESOLUTION, FULL_FROST, FrostCell, FrostSurface},
};
use bevy::{math::DVec3, mesh::VertexAttributeValues, prelude::*};
use std::path::Path;

pub struct Drape {
    frame: LocalFrame,
    radius: f64,
    side: usize,
    nominal: f64,
    ground: SurfaceMeshData,
    samples: Vec<(FrostCell, f64, f64)>,
    backdrop: bool,
}

impl Drape {
    /// This is a fixed visual attachment in Ground-local axes. In a rebased
    /// scene use DecorBodyPose::from_frame(site.frame).transform(active_frame)
    /// for the parent of both model and attachment, never reproject on the camera.
    pub fn load(
        root: &Path,
        site: &Site,
        terrain: &ForestTerrain,
        frost: &FrostSurface,
        nominal: f64,
        backdrop: bool,
    ) -> Result<Self, String> {
        let path = root.join(format!("museum/caps/{}.bin", site.id.family.key()));
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        if bytes.len() < 22 || &bytes[..4] != b"DRP2" {
            return Err(format!("invalid E200 drape: {}", path.display()));
        }
        let grid = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
        let radius = f64::from_le_bytes(bytes[6..14].try_into().unwrap());
        let height = f64::from_le_bytes(bytes[14..22].try_into().unwrap());
        if !(3..=257).contains(&grid)
            || grid % 2 == 0
            || bytes.len() != 22 + 4 * grid * grid
            || radius != site.radius_m
            || height != site.height_m
            || terrain.seed() != site.id.seed
            || frost.radius_m() != terrain.radius_m()
            || frost.face_resolution() != FINE_FACE_RESOLUTION
            || !nominal.is_finite()
            || nominal <= 0.
            || terrain
                .ground_position(site.direction)
                .is_none_or(|p| p.distance(site.frame.origin_body()) > 1e-7)
        {
            return Err(format!(
                "{}: drape does not match model or world",
                path.display()
            ));
        }
        let reach = radius + height;
        // A close-up needs a continuous border out to the edge of frame.
        // Extra rings are a rendering LOD only; object mode has none.
        let margin = if backdrop { 16 } else { 0 };
        let side = grid + margin * 2;
        let plane = |i: usize| {
            let t = (i as f64 - (side / 2) as f64) / (grid / 2) as f64;
            t * reach + t.signum() * (t.abs() - 1.).max(0.).powi(2) * reach * 70.
        };
        let mut ground = SurfaceMeshData::default();
        let mut samples = Vec::with_capacity(side * side);
        for j in 0..side {
            for i in 0..side {
                let x = plane(i);
                let z = plane(j);
                let point = site.frame.local_to_body(DVec3::new(x, 0., z));
                let g = terrain.sample(point).ok_or("invalid drape terrain")?;
                let cell = frost.cell_at(point).ok_or("invalid drape cell")?;
                let inside = |v| (margin..grid + margin).contains(&v);
                let (top, substrate) = if inside(i) && inside(j) {
                    let k = 22 + ((j - margin) * grid + i - margin) * 2;
                    let millimetres =
                        |n: usize| f64::from(u16::from_le_bytes([bytes[n], bytes[n + 1]])) / 1000.;
                    (millimetres(k), millimetres(k + 2 * grid * grid))
                } else {
                    (0., 0.)
                };
                if top > height + 0.001 || substrate > top {
                    return Err("invalid drape envelope".into());
                }
                // Reach is projected onto the immutable sample on the sphere.
                // Keep the drape independent from support and collision.
                let ground_y = site.frame.body_to_local(g.ground_position()).y;
                let rise = |h: f64| if h > 0. { (h - ground_y).max(0.) } else { 0. };
                samples.push((cell, rise(top), rise(substrate)));
                ground.vertices.push(SurfaceVertex {
                    body_position: g.ground_position(),
                    body_normal: g.normal,
                    direction: g.direction,
                    uv0: [x as f32 * 0.36, z as f32 * 0.36],
                    support_elevation_m: g.elevation_m,
                    moisture: g.moisture as f32,
                    water_kind: g.water,
                });
                if i > 0 && j > 0 {
                    let k = (j * side + i) as u32;
                    let up = k - side as u32;
                    ground
                        .indices
                        .extend_from_slice(&[up - 1, k - 1, k, up - 1, k, up]);
                }
            }
        }
        Ok(Self {
            frame: site.frame,
            radius: frost.radius_m(),
            side,
            nominal,
            ground,
            samples,
            backdrop,
        })
    }

    pub fn ground_mesh(&self) -> Result<Mesh, String> {
        self.ground.to_bevy_mesh(self.frame).map_err(Into::into)
    }

    /// Close-up pointer mapping. Intersect the actual draw mesh, check the
    /// same coverage cutoff as the shader, then project its *local* X/Z to
    /// the identical canonical cell used for the specimen mask. There is no
    /// claim from this pick, and a bare foreground cannot select a back lip.
    pub fn pointer_cell(&self, mesh: &Mesh, ray: Ray3d, frost: &FrostSurface) -> Option<FrostCell> {
        use crate::preview_snow_coverage::{SnowCoverageMode, coverage_visible};
        use bevy::{
            math::Affine3A,
            mesh::Indices,
            picking::mesh_picking::ray_cast::{Backfaces, ray_mesh_intersection},
        };
        if frost.radius_m() != self.radius || frost.face_resolution() != FINE_FACE_RESOLUTION {
            return None;
        }
        let VertexAttributeValues::Float32x3(p) = mesh.attribute(Mesh::ATTRIBUTE_POSITION)? else {
            return None;
        };
        let Indices::U32(ids) = mesh.indices()? else {
            return None;
        };
        let hit = ray_mesh_intersection(
            ray,
            &Affine3A::IDENTITY,
            p,
            None,
            Some(ids),
            None,
            Backfaces::Include,
        )?;
        if !coverage_visible(mesh, &hit, SnowCoverageMode::ShaderVertexAlpha).ok()? {
            return None;
        }
        let q = DVec3::new(f64::from(hit.point.x), 0., f64::from(hit.point.z));
        let cell = frost.cell_at(self.frame.local_to_body(q))?;
        (frost.frost_cell(cell)? > 0).then_some(cell)
    }

    /// The covered model is already present before heating. Partly thawed
    /// regions expose it spatially. When lifted, its temporary snow drape
    /// settles back to the same local snow, never to an extra bare disc.
    pub fn mesh(&self, frost: &FrostSurface, present: f32) -> Result<Mesh, String> {
        if frost.radius_m() != self.radius
            || frost.face_resolution() != FINE_FACE_RESOLUTION
            || !(0. ..=1.).contains(&present)
        {
            return Err("drape requires matching confirmed frost and lift pose".into());
        }
        let mut mesh = self.ground_mesh()?;
        let n = self.side;
        let raw: Vec<f32> = self
            .samples
            .iter()
            .map(|(cell, _, _)| {
                frost
                    .frost_cell(*cell)
                    .map(|v| f32::from(v) / f32::from(FULL_FROST))
                    .ok_or("unknown E200 cell")
            })
            .collect::<Result<_, _>>()?;
        let VertexAttributeValues::Float32x3(positions) = mesh
            .attribute_mut(Mesh::ATTRIBUTE_POSITION)
            .ok_or("missing drape positions")?
        else {
            return Err("invalid drape positions".into());
        };
        // Smooth the silhouette of the visual lip. This is purely a lighting
        // and tessellation filter. Exact unfiltered cells own the collection.
        let mut smooth = raw.clone();
        let mut next = raw.clone();
        for _ in 0..6 {
            for y in 1..n - 1 {
                for x in 1..n - 1 {
                    let i = y * n + x;
                    next[i] = (4. * smooth[i]
                        + smooth[i - 1]
                        + smooth[i + 1]
                        + smooth[i - n]
                        + smooth[i + n])
                        * 0.125;
                }
            }
            std::mem::swap(&mut smooth, &mut next);
        }
        let mut colors = Vec::with_capacity(positions.len());
        for (i, p) in positions.iter_mut().enumerate() {
            let sheet = smooth[i];
            let edge = 4. * sheet * (1. - sheet);
            let (_, top, substrate) = self.samples[i];
            let rise = substrate as f32 + (top - substrate) as f32 * present;
            let normal = self
                .frame
                .vector_to_local(self.ground.vertices[i].body_normal)
                .as_vec3();
            let offset = normal * (sheet * self.nominal as f32) + Vec3::Y * (rise * sheet);
            *p = (Vec3::from_array(*p) + offset).to_array();
            let ice = (rise / self.nominal as f32).min(1.);
            let visible = if self.backdrop { sheet } else { sheet * ice };
            // Discard the last shallow visual fringe before it can z-fight
            // with the fixed floor. The E281 coverage helper sees this alpha.
            let alpha = if visible < 0.08 { 0. } else { visible };
            colors.push([1. - 0.33 * edge - 0.09 * ice, 1. - 0.08 * edge, 1., alpha]);
        }
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        mesh.compute_smooth_normals();
        Ok(mesh)
    }
}
