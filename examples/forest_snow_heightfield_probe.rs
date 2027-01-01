//! Native standalone diagnostic, actual heightfield shader + real paired Earth
//! geometry + compact 800m² frost cut. Captures are visual evidence, not an
//! automatic pixel or gameplay PASS. Run on a real GPU, never in unit tests.
#[path="../src/forest_planet/terrain.rs"] mod terrain;
#[path="../src/forest_planet/thaw.rs"] mod thaw;
#[path="../src/forest_planet/streaming.rs"] mod streaming;
#[path="../src/forest_planet/preview_streaming_mesh.rs"] mod preview_streaming_mesh;
#[path="../src/forest_planet/global_snow_heightfield.rs"] mod global_snow_heightfield;
#[path="../src/forest_planet/global_snow_heightfield_material.rs"] mod global_snow_heightfield_material;
#[path="support/forest_snow_heightfield_proof.rs"] mod proof;

use bevy::{asset::RenderAssetUsages,math::DVec3,prelude::*,
    render::{render_resource::{Extent3d,TextureDimension,TextureFormat},view::screenshot::{Screenshot,save_to_disk}},
    window::{PrimaryWindow,PresentMode}};
use global_snow_heightfield_material::{SnowHeightfieldPlugin,snow_heightfield_material,padded_snow_aabb};
use std::{path::PathBuf,time::{Duration,Instant},io::Write};

#[derive(Resource)]
struct Probe{fixture:proof::Fixture,pages:Option<[global_snow_heightfield::SnowHeightfieldPage;2]>,out:PathBuf,started:Instant,first_ready:Option<Instant>,previous:Option<Instant>,
    rows:Vec<(u64,u128,u128)>,frames:u64,requested:usize,paths:Vec<PathBuf>,capture_at:Option<Instant>,initial_area:f64,
    pair_bytes:usize,triangles:usize,diagnostic:bool,finished:bool}
#[derive(Component)] struct ProbeCamera;

fn map_image(images:&mut Assets<Image>,pixel:[u8;4],srgb:bool)->Handle<Image>{
    images.add(Image::new(Extent3d{width:1,height:1,depth_or_array_layers:1},TextureDimension::D2,pixel.to_vec(),
        if srgb{TextureFormat::Rgba8UnormSrgb}else{TextureFormat::Rgba8Unorm},RenderAssetUsages::MAIN_WORLD|RenderAssetUsages::RENDER_WORLD))
}
fn setup(mut commands:Commands,mut meshes:ResMut<Assets<Mesh>>,mut images:ResMut<Assets<Image>>,
    mut earth_materials:ResMut<Assets<StandardMaterial>>,mut snow_materials:ResMut<Assets<global_snow_heightfield_material::SnowHeightfieldMaterial>>,
    mut probe:ResMut<Probe>){
    let pages=probe.pages.take().expect("actual fixed paired heightfield pages");let f=&probe.fixture;
    // Deliberately diagnostic neutral texture swatches: coverage and shadow
    // visibility, not approval of the product's separate authored art maps.
    let snow_maps=[map_image(&mut images,[235,240,245,255],true),map_image(&mut images,[128,128,255,255],false),map_image(&mut images,[255,255,255,255],false)];
    let earth=earth_materials.add(StandardMaterial{base_color:Color::srgb(0.20,0.42,0.14),perceptual_roughness:0.95,..default()});
    let frame=f.frame;let origin=frame.origin_body();
    let body_from_local=Mat3::from_cols((frame.local_to_body(DVec3::X)-origin).as_vec3(),(frame.local_to_body(DVec3::Y)-origin).as_vec3(),(frame.local_to_body(DVec3::Z)-origin).as_vec3());
    for (geometry,page) in f.geometries.iter().zip(pages){
        let mesh=meshes.add(geometry.earth_mesh(frame).expect("actual indexed ground mesh"));
        commands.spawn((Name::new("Actual fixed Earth"),Mesh3d(mesh),MeshMaterial3d(earth.clone()),Transform::IDENTITY));
        let dims=page.rect.texture_dimensions();let core=UVec2::new(page.rect.width,page.rect.height);
        let snow_mesh=page.to_bevy_mesh(frame).expect("actual heightfield mesh");
        let mut min=Vec3::splat(f32::INFINITY);let mut max=Vec3::splat(f32::NEG_INFINITY);
        for x in [page.bounds.min_body.x,page.bounds.max_body.x]{for y in [page.bounds.min_body.y,page.bounds.max_body.y]{for z in [page.bounds.min_body.z,page.bounds.max_body.z]{
            let q=frame.body_to_local(DVec3::new(x,y,z)).as_vec3();min=min.min(q);max=max.max(q);
        }}}
        let bounds=bevy::camera::primitives::Aabb::from_min_max(min,max);
        let bounds=padded_snow_aabb(bounds,0.20).expect("conservative displaced bound");
        let mask=images.add(Image::new(Extent3d{width:dims[0],height:dims[1],depth_or_array_layers:1},TextureDimension::D2,page.texels,
            TextureFormat::R8Unorm,RenderAssetUsages::MAIN_WORLD|RenderAssetUsages::RENDER_WORLD));
        let material=snow_heightfield_material(mask,core,page.edge_owns_boundary,page.corner_texels.map(|v|UVec2::new(v[0],v[1])),
            frame.body_to_local(DVec3::ZERO).as_vec3(),0.20,StandardMaterial{base_color:Color::WHITE,perceptual_roughness:0.9,..default()},snow_maps.clone(),body_from_local,origin.as_vec3(),true)
            .expect("real heightfield material");
        commands.spawn((Name::new("Exact opaque displaced Frost"),Mesh3d(meshes.add(snow_mesh)),MeshMaterial3d(snow_materials.add(material)),Transform::IDENTITY,bounds));
    }
    commands.spawn((ProbeCamera,Camera3d::default(),Transform::from_xyz(0.,2.,24.).looking_at(Vec3::ZERO,Vec3::Y)));
    // A real oblique shadow-producing light; inspect the cleared Earth and
    // adjacent positive thin snow under grazing views in the resulting PNGs.
    commands.spawn((DirectionalLight{illuminance:15_000.,shadow_maps_enabled:true,..default()},
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ,-0.6,0.7,0.))));
    probe.started=Instant::now();
}
fn surface_eye(f:&proof::Fixture,x:f64,z:f64,height:f64)->Option<Vec3>{
    let dir=f.frame.local_to_body(DVec3::new(x,0.,z)).try_normalize()?;
    let ground=f.terrain.ground_position(dir)?;Some(f.frame.body_to_local(ground+dir*height).as_vec3())
}
fn update(mut commands:Commands,mut p:ResMut<Probe>,mut camera:Single<&mut Transform,With<ProbeCamera>>,
    window:Single<&Window,With<PrimaryWindow>>,mut exit:MessageWriter<AppExit>){
    if p.finished{return;}
    let now=Instant::now();let elapsed=now.duration_since(p.started);
    if elapsed>Duration::from_secs(30){eprintln!("SNOW_HEIGHTFIELD_NATIVE_FAIL capture deadline");p.finished=true;exit.write(AppExit::error());return;}
    // Startup/warmup excluded from the low-overhead app timing; this is a
    // fixture camera orbit, not a production input/authority benchmark.
    if elapsed<Duration::from_secs(4){return;}
    if !window.focused{return;}
    let first=*p.first_ready.get_or_insert(now);let t=now.duration_since(first).as_secs_f64();
    p.frames+=1;
    let dt=p.previous.map_or(0,|prev|now.duration_since(prev).as_nanos());p.previous=Some(now);
    let frame=p.frames;p.rows.push((frame,now.duration_since(first).as_nanos(),dt));
    let phase=(t*0.42).min(std::f64::consts::TAU);
    let (radius,height)=if t<8.{(24.,1.65)}else{(13.,6.)};
    let x=phase.cos()*radius;let z=phase.sin()*radius;
    let Some(eye)=surface_eye(&p.fixture,x,z,height)else{eprintln!("SNOW_HEIGHTFIELD_NATIVE_FAIL actual camera surface");p.finished=true;exit.write(AppExit::error());return;};
    **camera=Transform::from_translation(eye).looking_at(Vec3::new(0.,0.15,0.),Vec3::Y);
    const TIMES:[f64;5]=[0.8,2.7,5.0,7.2,9.5];
    if p.requested<TIMES.len()&&t>=TIMES[p.requested]{
        let path=p.out.join(format!("seam-grazing-{:02}.png",p.requested));
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path.clone()));
        p.paths.push(path);p.requested+=1;p.capture_at=Some(now);
    }
    if p.requested==TIMES.len()&&t>=10.5&&p.paths.iter().all(|path|std::fs::metadata(path).is_ok_and(|m|m.is_file()&&m.len()>0)){
        let path=p.out.join("fixture-app.tsv");
        let result=(||->std::io::Result<()> {
            let file=std::fs::OpenOptions::new().create_new(true).write(true).open(path)?;let mut w=std::io::BufWriter::new(file);
            writeln!(w,"frame\telapsed_ns\tapp_gap_ns")?;
            for &(id,t,dt) in &p.rows{writeln!(w,"{id}\t{t}\t{dt}")?;}w.flush()
        })();
        if let Err(e)=result{eprintln!("SNOW_HEIGHTFIELD_NATIVE_FAIL {e}");exit.write(AppExit::error());}else{
            println!("SNOW_HEIGHTFIELD_NATIVE_CAPTURE_COMPLETE captures={} frames={} exact_fixture_area_m2={} pair_bytes={} fixed_triangles={} resolution={}x{} present_mode={:?} gpu_diagnostics={} pixels_review_required=true gameplay_receipt_proof=false",p.paths.len(),p.frames,p.initial_area,p.pair_bytes,p.triangles,window.physical_width(),window.physical_height(),window.present_mode,p.diagnostic);
            exit.write(AppExit::Success);
        }p.finished=true;
    }
}
fn main()->AppExit{
    let Some(out)=std::env::args_os().nth(1).map(PathBuf::from)else{eprintln!("Supply new absolute evidence directory");return AppExit::error();};
    if !out.is_absolute()||out.exists()||std::fs::create_dir(&out).is_err(){eprintln!("Need new absolute private output directory");return AppExit::error();}
    let mut f=match proof::fixture(){Ok(f)=>f,Err(e)=>{eprintln!("SNOW_HEIGHTFIELD_NATIVE_FAIL {e}");return AppExit::error();}};
    let delta=match f.thaw(){Ok(d)=>d,Err(e)=>{eprintln!("SNOW_HEIGHTFIELD_NATIVE_FAIL {e}");return AppExit::error();}};
    let pages=match f.pages(2){Ok(p)=>p,Err(e)=>{eprintln!("SNOW_HEIGHTFIELD_NATIVE_FAIL {e}");return AppExit::error();}};
    let area=delta.newly_thawed_m2;let pair_bytes=pages.iter().map(|p|p.texels.len()).sum();let triangles=pages.iter().map(|p|p.mesh.triangle_count()).sum();
    let diagnostic=std::env::var("FOREST_HEIGHTFIELD_GPU_DIAGNOSTIC").as_deref()==Ok("1");
    let asset_root=std::env::var_os("FOREST_HEIGHTFIELD_ASSET_ROOT").map(PathBuf::from).unwrap_or_else(||std::env::current_dir().unwrap().join("assets"));
    let mut app=App::new();app.add_plugins(DefaultPlugins.set(AssetPlugin{file_path:asset_root.to_string_lossy().into_owned(),..default()})
        .set(WindowPlugin{primary_window:Some(Window{title:"E353 isolated heightfield fixture".into(),resolution:(1280,800).into(),present_mode:PresentMode::AutoNoVsync,..default()}),..default()}));
    app.add_plugins(SnowHeightfieldPlugin);
    if diagnostic{app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin);}
    app.insert_resource(Probe{fixture:f,pages:Some(pages),out,started:Instant::now(),first_ready:None,previous:None,rows:Vec::new(),frames:0,requested:0,paths:Vec::new(),capture_at:None,initial_area:area,pair_bytes,triangles,diagnostic,finished:false})
        .add_systems(Startup,setup).add_systems(Update,update);app.run()
}
