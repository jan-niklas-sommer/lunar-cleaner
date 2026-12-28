//! CPU verification of the actual latest packaged avatar/hand GLBs, not an
//! assertion that a GPU frame or the current user's playtest has been viewed.
#![allow(dead_code)]
#[path = "../src/forest_planet/global_player_avatar.rs"]
mod global_player_avatar;
#[path = "../src/forest_planet/preview_streaming_mesh.rs"]
mod preview_streaming_mesh;
#[path = "../src/forest_planet/streaming.rs"]
mod streaming;
#[path = "../src/forest_planet/terrain.rs"]
mod terrain;
#[path = "../src/forest_planet/thaw.rs"]
mod thaw;
fn main() {}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{
        asset::AssetPlugin, gltf::gltf, math::DVec3, prelude::*, world_serialization::WorldAsset,
    };
    use std::{fs, path::PathBuf};
    #[test]
    fn latest_real_glbs_and_accepted_pose() {
        let assets =
            PathBuf::from(std::env::var_os("FOREST_ASSET_ROOT").expect("verified staged package"));
        let source =
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("art/claude-cozy/infrastructure");
        let paths = [
            (
                global_player_avatar::HOST_BODY_ASSET,
                "player/host_lod0.glb",
                "Ground",
                10,
                16,
            ),
            (
                "forest/claude/infrastructure/equipment/hand_r_lod0.glb",
                "equipment/hand_r_lod0.glb",
                "Grip_R",
                4,
                8,
            ),
            (
                "forest/claude/infrastructure/equipment/hand_l_lod0.glb",
                "equipment/hand_l_lod0.glb",
                "Grip_L",
                4,
                8,
            ),
        ];
        for (path, authored, marker, skins, fingers) in paths {
            let p = assets.join(path);
            let a = fs::read(&p).unwrap();
            assert_eq!(
                a,
                fs::read(source.join(authored)).unwrap(),
                "exact authored {path}"
            );
            let glb = gltf::Gltf::open(&p).unwrap();
            let marker = glb.nodes().find(|n| n.name() == Some(marker)).unwrap();
            assert_eq!(marker.transform().decomposed().0, [0.; 3]);
            assert_eq!(glb.skins().count(), skins);
            assert!(glb.skins().all(|s| s.joints().count() == 2));
            assert_eq!(
                glb.nodes()
                    .filter(|n| n.name().is_some_and(|s| s.starts_with("Joint_Finger_")))
                    .count(),
                fingers
            );
            assert!(glb.meshes().count() > 0);
            println!(
                "E240_PLAYER_GLTF {path} bytes={} skins={skins} fingers={fingers} exact_source=true",
                a.len()
            );
        }
        // Real GLB handle and entity selection/pose: no native renderer needed.
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()))
            .init_asset::<WorldAsset>();
        let world = app.world_mut();
        let mut avatar = global_player_avatar::GlobalPlayerAvatar::default();
        let foot = DVec3::Y * 2000.;
        let frame = preview_streaming_mesh::LocalFrame::from_radial(foot, DVec3::Y).unwrap();
        avatar
            .sync(world, frame, foot, DVec3::NEG_Z, true, false)
            .unwrap();
        let root = avatar.entity().unwrap();
        let tr = *world.get::<Transform>(root).unwrap();
        assert_eq!(tr.translation, Vec3::ZERO);
        assert!(
            (tr.forward().as_vec3() - frame.vector_to_local(DVec3::NEG_Z).as_vec3()).length()
                < 1e-6
        );
        assert_eq!(*world.get::<Visibility>(root).unwrap(), Visibility::Hidden); // pending scene
        let shifted =
            preview_streaming_mesh::LocalFrame::from_radial(foot + DVec3::X * 0.4, DVec3::Y)
                .unwrap();
        avatar
            .sync(world, shifted, foot, DVec3::NEG_Z, false, false)
            .unwrap();
        assert_eq!(avatar.entity(), Some(root));
        assert!(
            (world.get::<Transform>(root).unwrap().translation
                - shifted.body_to_local(foot).as_vec3())
            .length()
                < 1e-6
        );
        assert!(
            avatar
                .sync(world, shifted, foot, DVec3::NAN, true, false)
                .is_err()
        );
        assert_eq!(*world.get::<Visibility>(root).unwrap(), Visibility::Hidden);
        avatar.clear(world);
        assert!(world.get_entity(root).is_err());
        println!(
            "E240_PLAYER_POSE active_frame=true latest_exact=true pending_hidden=true invalid_hidden=true teardown=true"
        );
    }
}
