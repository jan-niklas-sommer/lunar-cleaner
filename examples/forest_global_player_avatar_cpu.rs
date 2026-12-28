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
        let source = std::env::var_os("FOREST_PLAYER_ALIAS_ROOT")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/models/player")
            });
        let paths = [
            (
                global_player_avatar::HOST_BODY_ASSET,
                "host.glb",
                "Ground",
                vec![6, 6, 12],
                16,
                5_932_592,
            ),
            (
                "models/player/hand_r.glb",
                "hand_r.glb",
                "Grip_R",
                vec![6],
                8,
                2_294_880,
            ),
            (
                "models/player/hand_l.glb",
                "hand_l.glb",
                "Grip_L",
                vec![6],
                8,
                2_294_696,
            ),
        ];
        for (path, alias, marker, skins, fingers, bytes) in paths {
            let p = assets.join(path);
            let a = fs::read(&p).unwrap();
            assert_eq!(a.len(), bytes, "latest winter asset size {path}");
            assert_eq!(
                a,
                fs::read(source.join(alias)).unwrap(),
                "exact production alias {path}"
            );
            let glb = gltf::Gltf::open(&p).unwrap();
            let marker = glb.nodes().find(|n| n.name() == Some(marker)).unwrap();
            assert_eq!(marker.transform().decomposed().0, [0.; 3]);
            assert_eq!(
                glb.skins().map(|s| s.joints().count()).collect::<Vec<_>>(),
                skins
            );
            assert_eq!(
                glb.nodes()
                    .filter(|n| n.name().is_some_and(|s| s.starts_with("Joint_Finger_")))
                    .count(),
                fingers
            );
            assert!(glb.meshes().count() > 0);
            let images = glb.images().count();
            if fingers == 16 {
                assert_eq!(images, 12);
                for image in glb.images() {
                    let gltf::image::Source::Uri { uri, .. } = image.source() else {
                        panic!("expected external winter body texture")
                    };
                    let filename = uri
                        .strip_prefix("texturen/")
                        .expect("production alias texture URI");
                    let actual = fs::read(p.parent().unwrap().join(uri)).unwrap();
                    assert_eq!(
                        actual,
                        fs::read(source.join("texturen").join(filename)).unwrap()
                    );
                    assert_eq!(&actual[..8], b"\x89PNG\r\n\x1a\n");
                }
            } else {
                assert_eq!(images, 6);
                assert!(
                    glb.images()
                        .all(|i| matches!(i.source(), gltf::image::Source::View { .. }))
                );
            }
            println!(
                "E240_WINTER_PLAYER_GLTF {path} bytes={} skins={:?} fingers={fingers} textures={images} exact_alias=true",
                a.len(),
                skins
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
