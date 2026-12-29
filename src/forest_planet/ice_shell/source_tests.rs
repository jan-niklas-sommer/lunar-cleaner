//! CPU-only geometry audit. Point FOREST_ASSET_ROOT at each complete stage in
//! turn. Both tree banks use the same paths. This test never selects a bank.
use super::*;
use crate::global_decor_render::approved_species;
use bevy::gltf::gltf;
use std::{fs, path::Path};

fn source(path: &Path, house: Option<&Exterior>) -> (Builder, usize) {
    let bytes = fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let file = gltf::Gltf::from_slice(&bytes).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    // The native decor loader requests Scene(0) and visits mesh children
    // using a stack. Keep the actual hierarchy, including empty leaf nodes.
    let mut stack: Vec<_> = file
        .scenes()
        .next()
        .unwrap()
        .nodes()
        .map(|n| (n, Mat4::IDENTITY))
        .collect();
    let mut builder = Builder::default();
    let mut source_faces = 0;
    while let Some((node, parent)) = stack.pop() {
        let local = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        let det = local.determinant();
        assert!(det.is_finite() && det != 0., "{}", path.display());
        stack.extend(node.children().map(|n| (n, local)));
        let Some(mesh) = node.mesh() else { continue };
        for p in mesh.primitives().collect::<Vec<_>>().into_iter().rev() {
            let material = p.material().name().unwrap_or("");
            if let Some(exterior) = house
                && (mesh.name() != Some("Root") || !exterior.accepts_material(material))
            {
                continue;
            }
            assert_eq!(p.mode(), gltf::mesh::Mode::Triangles);
            let reader = p.reader(|_| file.blob.as_deref());
            let vertices: Vec<_> = reader
                .read_positions()
                .unwrap()
                .map(|v| local.transform_point3(Vec3::from_array(v)))
                .collect();
            assert!(vertices.iter().all(|v| v.is_finite()), "{}", path.display());
            let indices: Vec<_> = reader
                .read_indices()
                .expect("indexed vegetation GLB")
                .into_u32()
                .collect();
            assert_eq!(indices.len() % 3, 0);
            for t in indices.chunks_exact(3) {
                let mut tri = [t[0], t[1], t[2]].map(|i| vertices[i as usize]);
                if det < 0. {
                    tri.swap(1, 2);
                }
                let mut push = |t| {
                    builder.push(t);
                    source_faces += 1;
                };
                if let Some(exterior) = house {
                    exterior.emit(material, tri, &mut push);
                } else {
                    push(tri);
                }
            }
        }
    }
    (builder, source_faces)
}

fn area([a, b, c]: [Vec3; 3]) -> Vec3 {
    (b - a).cross(c - a)
}

#[test]
#[ignore = "needs staged FOREST_ASSET_ROOT, run separately for original and HD"]
fn staged_vegetation_all_lods_keep_valid_ice_surfaces() {
    let vegetation = approved_species().filter_map(|s| {
        let family = super::super::nature_family(s.stem)?;
        Some((format!("forest/nature/{}", s.stem), family))
    });
    audit(vegetation, 26);
}

#[test]
#[ignore = "needs staged FOREST_ASSET_ROOT with all 24 original building GLBs"]
fn staged_building_all_lods_keep_valid_ice_surfaces() {
    let buildings = exterior::models().map(|m| (format!("forest/claude/{m}"), Family::House(m)));
    audit(buildings, 8);
}

fn audit(models: impl Iterator<Item = (String, Family)>, expected: usize) {
    let root = std::env::var_os("FOREST_ASSET_ROOT").expect("staged forest assets");
    let root = Path::new(&root);
    let cfg = IceSettings::load(root).unwrap();
    let mut totals = (0, 0, 0, 0);
    let mut issues = Vec::new();
    for (stem, family) in models {
        let (width, exterior) = match family {
            Family::Wood => (cfg.baum_m, None),
            Family::Rock => (cfg.fels_m, None),
            Family::House(m) => (cfg.haus_m, Some(Exterior::for_model(m).unwrap())),
        };
        for lod in 0..=2 {
            let name = format!("{stem}_lod{lod}.glb");
            let (builder, raw) = source(&root.join(&name), exterior.as_ref());
            let (points, faces) = (builder.points.len(), builder.tris.len());
            let Some(skin) = builder.finish(width) else {
                issues.push(format!(
                    "{name}: builder rejected {points} points, {faces} faces"
                ));
                continue;
            };
            let mesh = skin.mesh().expect("frozen mesh");
            assert!(skin.vertices.len() <= MAX_OBJECT_VERTEX_SAMPLES, "{name}");
            assert_eq!(mesh.count_vertices(), skin.vertices.len());
            assert_eq!(mesh.indices().unwrap().len(), skin.tris.len() * 3);
            let bad_vertices = skin
                .vertices
                .iter()
                .enumerate()
                .filter(|(i, v)| {
                    !v.base.is_finite()
                        || !v.live().is_finite()
                        || !v.rest().is_finite()
                        || v.shown != 1.
                        || !v.normal.is_finite()
                        || !v.frost.is_finite()
                        || !v.thickness.is_finite()
                        || if *i < points {
                            (v.rest() - v.base).dot(v.normal) <= 0.
                        } else {
                            v.rest() != v.base
                        }
                })
                .count();
            // The projected area is multi-affine in the three melt weights.
            // Check every corner independently against the welded source face.
            let inverted = skin.tris[..faces]
                .iter()
                .filter(|t| {
                    let v = t.map(|i| skin.vertices[i as usize]);
                    let base = area(v.map(|p| p.base));
                    (0..8).any(|mask| {
                        let p = [0, 1, 2].map(|i| {
                            if mask & (1 << i) == 0 {
                                v[i].base
                            } else {
                                v[i].rest()
                            }
                        });
                        area(p).dot(base) <= 0.
                    })
                })
                .count();
            // Return strips intentionally collapse at zero ice, not at full lift.
            let collapsed = skin.tris[faces..]
                .iter()
                .filter(|t| {
                    area(t.map(|i| skin.vertices[i as usize].rest())).length_squared() == 0.
                })
                .count();
            if raw != faces || bad_vertices + inverted + collapsed != 0 {
                issues.push(format!(
                    "{name}: dropped={} invalid_vertices={bad_vertices} \
                     inverted_or_flat={inverted} flat_rim={collapsed}",
                    raw - faces
                ));
            }
            totals.0 += 1;
            totals.1 += raw;
            totals.2 += skin.vertices.len();
            totals.3 += skin.tris.len();
        }
    }
    eprintln!(
        "ICE_STAGED root={} files={} source_faces={} vertices={} ice_faces={}",
        root.display(),
        totals.0,
        totals.1,
        totals.2,
        totals.3
    );
    assert!(issues.is_empty(), "{}", issues.join("\n"));
    assert_eq!(totals.0, expected * 3, "approved ice families x 3 LODs");
}
