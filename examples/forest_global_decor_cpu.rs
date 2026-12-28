//! E244 global decor integration contracts, CPU/ECS only. This harness uses
//! the exact seeded world and existing staged assets; no GPU or second game
//! renderer. Native registration/visual gate belongs to the globe entry.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_decor_render.rs"]
mod global_decor_render;
#[path = "../src/forest_planet/global_decor_runtime.rs"]
mod global_decor_runtime;
#[path = "../src/forest_planet/global_decor_stream.rs"]
mod global_decor_stream;
#[path = "../src/forest_planet/global_masonry.rs"]
mod global_masonry;
#[path = "../src/forest_planet/layout.rs"]
mod layout;
#[path = "../src/forest_planet/preview_global_layout.rs"]
mod preview_global_layout;
#[path = "../src/forest_planet/preview_global_roads.rs"]
mod preview_global_roads;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/preview_world_placements.rs"]
mod preview_world_placements;
#[path = "../src/forest_planet/preview_world_support.rs"]
mod preview_world_support;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
fn main() {}

#[cfg(test)]
mod integration {
    use super::*;
    use bevy::{
        asset::AssetPlugin, math::DVec3, prelude::*, world_serialization::WorldSerializationPlugin,
    };
    use global_decor_render::{
        DecorApproachStep, DecorBodyPose, DecorIdentity, DecorMaterials, DecorScene,
        DecorStepGeometry, DecorStepVisual,
    };
    use global_decor_runtime::GlobalDecorRuntime;
    use global_decor_stream::{DecorId, DecorLod, DecorSettings};
    use layout::{ForestLayout, ForestLayoutSettings, VegetationKind};
    use preview_streaming_mesh::LocalFrame;
    use std::{
        collections::{BTreeMap, BTreeSet},
        path::PathBuf,
    };
    use terrain::ForestTerrain;
    const R: f64 = 2000.;
    fn assets() -> PathBuf {
        std::env::var_os("FOREST_DECOR_ASSET_ROOT")
            .or_else(|| std::env::var_os("FOREST_ASSET_ROOT"))
            .map(PathBuf::from)
            .expect("use existing verified forest asset staging root")
    }
    fn step_factory(world: &mut World, g: DecorStepGeometry) -> Result<DecorStepVisual, String> {
        let mesh = global_masonry::step_mesh(g.size, g.center);
        Ok(DecorStepVisual::authored(
            world.resource_mut::<Assets<Mesh>>().add(mesh),
        ))
    }
    fn direction_by(q: DVec3, heading: DVec3, metres: f64) -> DVec3 {
        let a = metres / R;
        (q * a.cos() + heading * a.sin()).normalize()
    }
    #[test]
    fn actual_globe_decor_projection_steps_and_rebase_single_owner() {
        let terrain = ForestTerrain::new(42, R).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = *layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let frame = LocalFrame::from_radial(home.ground_position, home.direction).unwrap();
        let root = assets();
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin {
                file_path: root.to_string_lossy().into_owned(),
                ..default()
            },
            WorldSerializationPlugin,
        ));
        app.insert_resource(Assets::<Mesh>::default());
        let mats = DecorMaterials {
            cube: Handle::default(),
            step: Handle::default(),
        };
        let mut runtime =
            GlobalDecorRuntime::new(&layout, &terrain, DecorSettings::globe_preview()).unwrap();
        let first = runtime
            .tick_with(
                app.world_mut(),
                &layout,
                &terrain,
                home.direction,
                frame,
                &mats,
                step_factory,
                |_, _, _| false,
            )
            .unwrap();
        assert!(
            first.road_patch_changed && first.habitat_patch_changed && first.road_set_changed()
        );
        assert_eq!(
            runtime.visible_roots(),
            0,
            "native scene assets are pending in CPU-only harness"
        );
        assert!(!runtime.ready_within(home.direction, 150.));
        assert!(runtime.resident_roots() <= 516);
        assert!(runtime.support().buildings().count() > 0);
        assert!(
            runtime
                .roads()
                .all(|r| runtime.root(DecorId::Road(r.id)).is_none())
        );
        let p = runtime
            .project_presentation(&layout, &terrain)
            .unwrap()
            .unwrap();
        assert_eq!(p.key, first.presentation.unwrap());
        assert_eq!(
            p.layout.roads.iter().map(|r| r.id).collect::<BTreeSet<_>>(),
            runtime.roads().map(|r| r.id).collect()
        );
        assert_eq!(
            p.layout
                .vegetation
                .iter()
                .map(|v| DecorId::Vegetation(v.anchor.id))
                .collect::<BTreeSet<_>>(),
            runtime
                .residents()
                .filter(|r| matches!(r.id(), DecorId::Vegetation(_)))
                .map(|r| r.id())
                .collect()
        );
        let road = preview_global_roads::road_mesh(&terrain, &layout, &p.layout, p.frame)
            .expect("actual existing joined roads from exact published IDs");
        assert!(road.count_vertices() > 0 && road.attribute(Mesh::ATTRIBUTE_POSITION).is_some());
        let root_map = runtime
            .residents()
            .filter_map(|r| runtime.root(r.id()).map(|e| (r.id(), e)))
            .collect::<BTreeMap<_, _>>();
        let mut step_query = app
            .world_mut()
            .query_filtered::<(&Mesh3d, &Transform), With<DecorApproachStep>>();
        let steps = step_query.iter(app.world()).count();
        assert!(steps > 0);
        for (mesh, tr) in step_query.iter(app.world()) {
            assert_eq!(
                tr.scale,
                Vec3::ONE,
                "authored dimension mesh is not scaled again"
            );
            let m = app.world().resource::<Assets<Mesh>>().get(&mesh.0).unwrap();
            assert!(
                m.attribute(Mesh::ATTRIBUTE_UV_0).is_some()
                    && m.attribute(Mesh::ATTRIBUTE_TANGENT).is_some()
            );
        }
        let first_id = *root_map.keys().next().unwrap();
        let first_root = root_map[&first_id];
        let old_pose = *app.world().get::<DecorBodyPose>(first_root).unwrap();
        let presence = runtime.presence(first_id).unwrap();
        assert!(presence.visible.is_none() && presence.pending_main.is_some());
        assert_eq!(
            *app.world()
                .get::<Visibility>(presence.pending_main.unwrap())
                .unwrap(),
            Visibility::Hidden
        );
        let shifted = frame
            .with_origin(home.ground_position + home.access_heading * 12.)
            .unwrap();
        let rebased = runtime
            .tick_with(
                app.world_mut(),
                &layout,
                &terrain,
                home.direction,
                shifted,
                &mats,
                step_factory,
                |_, _, _| false,
            )
            .unwrap();
        assert!(
            rebased.delta.is_empty()
                && !rebased.road_patch_changed
                && !rebased.habitat_patch_changed
        );
        assert_eq!(rebased.presentation, first.presentation);
        assert_eq!(runtime.root(first_id), Some(first_root));
        assert_eq!(
            app.world().get::<DecorBodyPose>(first_root).unwrap().origin,
            old_pose.origin
        );
        let near = direction_by(home.direction, home.access_heading, 0.8);
        let moved = runtime
            .tick_with(
                app.world_mut(),
                &layout,
                &terrain,
                near,
                shifted,
                &mats,
                step_factory,
                |_, _, _| false,
            )
            .unwrap();
        assert!(
            moved.delta.is_empty() && !moved.road_patch_changed && !moved.habitat_patch_changed
        );
        let far = direction_by(home.direction, home.access_heading, 18.);
        let far_frame =
            LocalFrame::from_radial(terrain.ground_position(far).unwrap(), far).unwrap();
        let changed = runtime
            .tick_with(
                app.world_mut(),
                &layout,
                &terrain,
                far,
                far_frame,
                &mats,
                step_factory,
                |_, _, _| false,
            )
            .unwrap();
        assert!(changed.road_patch_changed && changed.habitat_patch_changed);
        assert_ne!(changed.presentation.unwrap().anchor, p.key.anchor);
        let p2 = runtime
            .project_presentation(&layout, &terrain)
            .unwrap()
            .unwrap();
        assert_eq!(p2.key, changed.presentation.unwrap());
        for r in runtime.residents() {
            if let Some(&old) = root_map.get(&r.id()) {
                assert_eq!(runtime.root(r.id()), Some(old), "retained anchor identity");
            }
        }
        assert!(runtime.resident_roots() <= 516);
        let mut q = app.world_mut().query::<(&DecorScene, &Name)>();
        for (_, n) in q.iter(app.world()) {
            assert!(
                root.join(n.as_str()).is_file(),
                "missing actual requested scene {}",
                n.as_str()
            );
        }
        runtime.reset(app.world_mut(), &layout, &terrain).unwrap();
        assert!(runtime.presentation_key().is_none());
        assert_eq!(runtime.support().buildings().count(), 0);
        assert_eq!(
            app.world_mut()
                .query_filtered::<Entity, With<DecorIdentity>>()
                .iter(app.world())
                .count(),
            0
        );
        println!(
            "E244_DECOR_INTEGRATION seed=42 roots_initial={} actual_joined_road_vertices={} authored_steps={steps} stable_rebase=true selected_patch_recenter=true asset_paths_present=true reset_roots=0 native_instance_gate=unverified",
            root_map.len(),
            road.count_vertices()
        );
    }
    #[test]
    fn actual_staged_scene_bank_and_slope_contact_contract() {
        let root = assets();
        let manifest = std::fs::read_to_string(root.join("forest/asset-manifest.json"))
            .expect("existing exact stage manifest");
        let verify = |path: &str| {
            use std::io::Read;
            let mut file = std::fs::File::open(root.join(path))
                .unwrap_or_else(|e| panic!("actual staged GLB {path}: {e}"));
            let mut header = [0u8; 12];
            file.read_exact(&mut header).unwrap();
            assert_eq!(&header[..4], b"glTF");
            assert_eq!(u32::from_le_bytes(header[4..8].try_into().unwrap()), 2);
            assert_eq!(
                u64::from(u32::from_le_bytes(header[8..12].try_into().unwrap())),
                file.metadata().unwrap().len()
            );
            assert!(
                manifest.contains(&format!("\"path\": \"{path}\"")),
                "stage manifest missing exact runtime path {path}"
            );
        };
        let species = global_decor_render::approved_species().collect::<Vec<_>>();
        assert_eq!(species.len(), 44);
        for s in &species {
            for lod in 0..3 {
                // Actual global and local source is the one approved original,
                // not either stale Claude alias.
                verify(&format!("forest/nature/{}_lod{lod}.glb", s.stem));
                assert!(manifest.contains(&format!("\"art/vegetation/{}_lod{lod}.glb\"", s.stem)));
                for prefix in ["forest/claude/nature/", "forest/claude/vegetation/"] {
                    let old = format!("{prefix}{}_lod{lod}.glb", s.stem);
                    assert!(
                        !root.join(&old).exists(),
                        "stale alternate vegetation bank: {old}"
                    );
                    assert!(!manifest.contains(&format!("\"path\": \"{old}\"")));
                }
            }
        }
        assert!(!root.join("forest/claude/nature").exists());
        assert!(!root.join("forest/claude/vegetation").exists());
        for name in ["nav-map-48", "nav-homebase-48", "ice-snow-48"] {
            let path = format!("studio/cozy/icons/status/raster/{name}.png");
            assert_eq!(
                &std::fs::read(root.join(&path)).unwrap()[..8],
                b"\x89PNG\r\n\x1a\n"
            );
            assert!(manifest.contains(&format!("\"path\": \"{path}\"")));
        }
        let terrain = ForestTerrain::new(42, R).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let mut models = BTreeSet::new();
        for village in layout.villages() {
            for b in preview_world_placements::place_village(&layout, &terrain, village.id)
                .unwrap()
                .buildings
            {
                models.insert(b.model);
            }
        }
        for model in &models {
            for lod in [DecorLod::Lod0, DecorLod::Lod1, DecorLod::Lod2] {
                let (base, frost) = global_decor_render::building_paths(model, lod);
                verify(&base);
                verify(&frost);
            }
        }
        let c =
            DVec3::new(1446.9017256407262, -10.703113103643707, -1380.8840731273206).normalize();
        let patch = preview_global_layout::project_patch(
            &layout,
            &terrain,
            preview_global_layout::PatchBasis::new(c, R).unwrap(),
            preview_global_layout::PatchBounds::symmetric(110.).unwrap(),
        )
        .unwrap();
        let mut groundcovers = 0;
        let mut trees = 0;
        for v in patch.vegetation {
            let a = v.anchor;
            let n = terrain.sample(a.direction).unwrap().normal;
            if n.distance(a.direction) < 0.02 {
                continue;
            }
            let p = DecorBodyPose::plant(&a, &terrain).unwrap();
            assert_eq!(p.origin, a.ground_position);
            match a.kind {
                VegetationKind::Meadow | VegetationKind::ShorePlant => {
                    assert!(p.y.distance(n) < 1e-10);
                    assert!(p.x.dot(n).abs() < 1e-10 && p.z.dot(n).abs() < 1e-10);
                    groundcovers += 1;
                }
                VegetationKind::Conifer | VegetationKind::Broadleaf | VegetationKind::Birch => {
                    assert!(p.y.distance(a.direction) < 1e-10);
                    trees += 1;
                }
                _ => {}
            }
        }
        assert!(groundcovers > 0 && trees > 0);
        println!(
            "E244_DECOR_STAGE current_nature=132 approved_originals=132 claude_aliases=0 map_icons=3 building_models={} building_lods={} actual_slope_clumps={groundcovers} radial_trees={trees}",
            models.len(),
            models.len() * 6
        );
    }
}
