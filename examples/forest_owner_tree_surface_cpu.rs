//! E281 HD V3: isolated headless actual pinned wood surface collision proof.
//! No production activation; run only on the QA machine with verified HD assets.
#[path="../src/forest_planet/owner_tree_surface_collision.rs"]
mod owner_tree_surface_collision;
fn main() {}
#[cfg(test)]
mod tests {
    use super::*;
    use bevy::{animation::AnimationPlugin,asset::AssetPlugin,gltf::{GltfAssetLabel,GltfPlugin},
        image::ImagePlugin,math::DVec3,mesh::MeshPlugin,prelude::*,transform::TransformPlugin,
        world_serialization::{WorldAssetRoot,WorldInstance,WorldInstanceSpawner,WorldSerializationPlugin}};
    use owner_tree_surface_collision::*;
    use std::{path::{Path,PathBuf},time::Duration,process::Command,fs};
    #[derive(Clone)]
    struct CpuGltfPbr;
    impl bevy::gltf::extensions::GltfExtensionHandler for CpuGltfPbr {
        fn dyn_clone(&self) -> Box<dyn bevy::gltf::extensions::ErasedGltfExtensionHandler> {
            Box::new(self.clone())
        }
        fn on_root(
            &mut self,
            ctx: &mut bevy::asset::LoadContext<'_>,
            _: &bevy::gltf::gltf::Gltf,
            _: &bevy::gltf::GltfLoaderSettings,
        ) {
            ctx.add_labeled_asset(
                format!("{}/std", bevy::gltf::GltfAssetLabel::DefaultMaterial),
                bevy::pbr::gltf::standard_material_from_gltf_material(
                    &bevy::gltf::GltfMaterial::default(),
                ),
            );
        }
        fn on_material(
            &mut self,
            ctx: &mut bevy::asset::LoadContext<'_>,
            _: &bevy::gltf::gltf::Material,
            _: Handle<bevy::gltf::GltfMaterial>,
            mat: &bevy::gltf::GltfMaterial,
            label: &str,
        ) {
            ctx.add_labeled_asset(
                format!("{label}/std"),
                bevy::pbr::gltf::standard_material_from_gltf_material(mat),
            );
        }
        fn on_spawn_mesh_and_material(
            &mut self,
            ctx: &mut bevy::asset::LoadContext<'_>,
            _: &bevy::gltf::gltf::Primitive,
            _: &bevy::gltf::gltf::Mesh,
            _: &bevy::gltf::gltf::Material,
            e: &mut bevy::ecs::world::EntityWorldMut,
            label: &str,
        ) {
            e.insert(MeshMaterial3d(
                ctx.get_label_handle::<StandardMaterial>(format!("{label}/std")),
            ));
        }
    }

    fn app_with_assets(root: PathBuf) -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin {
                file_path: root.to_string_lossy().into_owned(),
                ..default()
            },
            TransformPlugin,
            WorldSerializationPlugin,
            MeshPlugin,
            ImagePlugin::default(),
            AnimationPlugin,
            GltfPlugin::default(),
        ));
        app.init_asset::<StandardMaterial>()
            .register_type::<MeshMaterial3d<StandardMaterial>>()
            .register_type::<Mesh3d>()
            .register_type::<Name>()
            .register_type::<Transform>()
            .register_type::<GlobalTransform>()
            .register_type::<ChildOf>()
            .register_type::<Children>()
            .register_type::<Visibility>()
            .register_type::<InheritedVisibility>()
            .register_type::<ViewVisibility>()
            .register_type::<bevy::camera::primitives::Aabb>()
            .register_type::<bevy::gltf::GltfExtras>()
            .register_type::<bevy::gltf::GltfSceneExtras>()
            .register_type::<bevy::gltf::GltfSceneName>()
            .register_type::<bevy::gltf::GltfMeshExtras>()
            .register_type::<bevy::gltf::GltfMeshName>()
            .register_type::<bevy::gltf::GltfMaterialExtras>()
            .register_type::<bevy::gltf::GltfMaterialName>()
            .register_type::<bevy::animation::AnimationTargetId>()
            .register_type::<bevy::animation::AnimatedBy>()
            .register_type::<AnimationPlayer>();
        app.world_mut()
            .resource_mut::<bevy::gltf::extensions::GltfExtensionHandlers>()
            .0
            .write_blocking()
            .push(Box::new(CpuGltfPbr));
        // RenderPlugin normally registers the preregistered real ImageLoader.
        // Explicit CPU registration is required for external PNG dependencies.
        app.register_asset_loader(bevy::image::ImageLoader::new(
            bevy::image::CompressedImageFormats::NONE,
        ));
        app.finish();
        app.cleanup();

        app
    }

    fn pinned_bytes(root:&Path,repo:&Path,stem:&str)->Result<(),String>{
        let runtime=runtime_lod0(stem)?;
        let staged=root.join(&runtime).canonicalize().map_err(|e|format!("{runtime}: {e}"))?;
        if !staged.starts_with(root){return Err("staged tree leaves verified root".into());}
        let spec=format!("{OWNER_TREE_SOURCE_COMMIT}:art/claude-cozy/nature/{stem}_lod0.glb");
        let original=Command::new("git").arg("-C").arg(repo).args(["cat-file","blob",&spec]).output()
            .map_err(|e|e.to_string())?;
        if !original.status.success(){return Err(format!("missing exact Git tree {spec}"));}
        if fs::read(&staged).map_err(|e|e.to_string())?!=original.stdout{return Err(format!("staged tree bytes differ from pin: {stem}"));}
        Ok(())
    }
    fn minimum_scale(stem:&str)->f32{
        // Exact global DecorBodyPose::plant min(scale_hint>=.80, cap).
        match stem {
            "conifers/pine_sapling"|"trees/frost_willow_c"=>0.48,
            "trees/frost_willow_b"=>0.54,"trees/mountain_birch"=>0.56,
            "trees/frost_willow_a"=>0.62,"conifers/creeping_mountain_pine"=>0.66,
            _=>0.80,
        }
    }
    fn wait_ready(app:&mut App,e:Entity){
        for _ in 0..3000 {
            app.update();
            if app.world().get::<WorldInstance>(e).is_some_and(|i|
                app.world().resource::<WorldInstanceSpawner>().instance_is_ready(**i)){return;}
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("actual original GLB scene did not become ready");
    }
    fn query(from:[Vec3;2],to:[Vec3;2],r:f32,tolerance:f32)->CapsuleSweep{
        CapsuleSweep{start:from,end:to,radius:r,curve_margin:0.,tolerance}
    }
    fn actual_samples(g:&OwnerTreeSurface,stem:&str){
        let scale=minimum_scale(stem);let bounds=g.actual_bounds();
        let r=0.30/scale;let body=1.74/scale;let tolerance=0.002/scale;
        let axis=|p:Vec3|[Vec3::new(p.x,r,p.z),Vec3::new(p.x,body-r,p.z)];
        // Choose a true triangle in the loaded woody mesh that intersects
        // the actual standing capsule at this family scale. No proxy/bounds
        // contact: E286 segment/triangle distance on the actual vertices.
        let (p,d2)=g.triangles().iter().filter_map(|t|{
            let center=(t.points[0]+t.points[1]+t.points[2])/3.;
            let [a,b]=axis(center);let d2=surface_distance_sq(a,b,t.points);
            (d2.is_finite()&&d2<f64::from(r*0.5).powi(2)&&center.y>=-0.03&&center.y<=body).then_some((center,d2))
        }).next().expect("actual grounded wood capsule surface witness");
        let span=(p.x-bounds.min.x).max(bounds.max.x-p.x)+r+0.20;
        let left=Vec3::new(p.x-span,0.,p.z);let right=Vec3::new(p.x+span,0.,p.z);
        let (a,b)=(axis(left),axis(right));
        assert_eq!(g.sweep_model(query(a,a,r,tolerance)).status,SurfaceSweepStatus::Clear, "{stem} left flank");
        assert_eq!(g.sweep_model(query(b,b,r,tolerance)).status,SurfaceSweepStatus::Clear, "{stem} right flank");
        let sweep=g.sweep_model(query(a,b,r,tolerance));
        assert!(matches!(sweep.status,SurfaceSweepStatus::Contact|SurfaceSweepStatus::ConservativeBlocked),"{stem} {sweep:?}");
        let reverse=g.sweep_model(query(b,a,r,tolerance));
        assert!(matches!(reverse.status,SurfaceSweepStatus::Contact|SurfaceSweepStatus::ConservativeBlocked),"{stem} {reverse:?}");
        // An independently witnessed actual triangle contact is reported
        // separately from the conservative full BVH decision above.
        assert!(d2<f64::from(r).powi(2));
        // Use the same geometry after a real arbitrary yaw/radial body-space
        // pose and actual uniform scale; old/new feet in body coordinates.
        let yaw=0.72_f64;let (si,co)=yaw.sin_cos();
        let x=DVec3::new(co,0.,si);let z=DVec3::new(-si,0.,co);let origin=DVec3::Y*2000.;
        let pose=OwnerTreePose::new(origin,x,DVec3::Y,z,f64::from(scale)).unwrap();
        let to_body=|v:Vec3|origin+(x*f64::from(v.x)+z*f64::from(v.z))*f64::from(scale);
        let (from,to)=(to_body(left),to_body(right));
        assert_eq!(g.sweep_body(pose,from,from,1.74,0.30,0.).unwrap().status,SurfaceSweepStatus::Clear);
        assert_eq!(g.sweep_body(pose,to,to,1.74,0.30,0.).unwrap().status,SurfaceSweepStatus::Clear);
        let oriented=g.sweep_body(pose,from,to,1.74,0.30,0.).unwrap();
        assert!(matches!(oriented.status,SurfaceSweepStatus::Contact|SurfaceSweepStatus::ConservativeBlocked),"{stem} {oriented:?}");
        // A genuine gap inside the aggregate XZ AABB, when one actually
        // exists for this body. No requirement every compact trunk has one.
        let mut clear_inside=0;
        for i in 1..5 {for j in 1..5 {
            let mut candidate=bounds.min.lerp(bounds.max,0.5);
            candidate.x=bounds.min.x+(bounds.max.x-bounds.min.x)*i as f32/5.;
            candidate.z=bounds.min.z+(bounds.max.z-bounds.min.z)*j as f32/5.;
            let a=axis(candidate);if g.sweep_model(query(a,a,r,tolerance)).status==SurfaceSweepStatus::Clear{clear_inside+=1;}
        }}
        let max_x=bounds.min.x.abs().max(bounds.max.x.abs());let max_z=bounds.min.z.abs().max(bounds.max.z.abs());
        let max_scale=match stem {"trees/dead_tree"=>1.,"conifers/pine_sapling"|"trees/frost_willow_c"|"trees/frost_willow_b"|"trees/mountain_birch"|"trees/frost_willow_a"|"conifers/creeping_mountain_pine"=>scale,_=>1.25};
        let extent=(max_x.hypot(max_z))*max_scale;
        println!("E281_HD_SURFACE family={stem} source_triangles={} zero_area={} position_vertices={} actual_triangles={} meshes={} scale_min={scale:.3} model_bounds={:?}..{:?} maxscale_broad_extent_m={extent:.4} actual_sample_distance_m={:.8} forward={:?} reverse={:?} oriented={:?} nodes={} triangles={} interval_tests={} clear_within_aabb_samples={clear_inside}",
            g.inventory.source_triangles,g.inventory.zero_area_triangles,g.inventory.vertices,g.triangles().len(),g.inventory.meshes,
            bounds.min,bounds.max,d2.sqrt()*f64::from(scale),sweep.status,reverse.status,oriented.status,
            sweep.visited_nodes.max(reverse.visited_nodes).max(oriented.visited_nodes),
            sweep.tested_triangles.max(reverse.tested_triangles).max(oriented.tested_triangles),
            sweep.interval_tests.max(reverse.interval_tests).max(oriented.interval_tests));
    }
    #[test]
    fn actual_pinned_all_13_lod0_surface_collision(){
        let root=PathBuf::from(std::env::var_os("FOREST_ASSET_ROOT").expect("verified isolated --owner-trees asset root"))
            .canonicalize().expect("actual asset root");
        let repo=std::env::var_os("FOREST_OWNER_TREE_SOURCE_REPO").map(PathBuf::from)
            .unwrap_or_else(||PathBuf::from(env!("CARGO_MANIFEST_DIR")));
        for stem in OWNER_TREE_FAMILIES{pinned_bytes(&root,&repo,stem).expect("exact actual LOD0 pinned Git bytes");}
        let mut app=app_with_assets(root);
        let mut cache=OwnerTreeSurfaceCache::new(1).unwrap();
        // One loaded real scene at a time; no GPU and no duplicate instance
        // of a family. The immutable collision BVH stays shared by family.
        for stem in OWNER_TREE_FAMILIES {
            let path=runtime_lod0(stem).unwrap();
            let handle=app.world().resource::<AssetServer>().load(GltfAssetLabel::Scene(0).from_asset(path.clone()));
            let entity=app.world_mut().spawn((Name::new(path),WorldAssetRoot(handle),Transform::IDENTITY,Visibility::Inherited)).id();
            wait_ready(&mut app,entity);
            let pointer={let g=cache.capture_ready(app.world(),entity,stem,1).expect("actual loaded woody LOD0 triangles");
                actual_samples(g,stem);g as *const OwnerTreeSurface};
            let same=cache.capture_ready(app.world(),entity,stem,1).unwrap() as *const OwnerTreeSurface;
            assert_eq!(pointer,same,"same family collision body must be reused");
            assert!(cache.capture_ready(app.world(),entity,stem,2).is_err());
            app.world_mut().despawn(entity);app.update();
        }
        assert_eq!(cache.len(),OWNER_TREE_FAMILIES.len());
        println!("E281_HD_SURFACE_CANDIDATE actual_lod0=13 exact_pinned_bytes=true shared_family_cache=true two_sided_surfaces=true closed_volume=false native_integration=false");
    }
}
