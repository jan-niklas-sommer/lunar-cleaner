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

use bevy::{asset::RenderAssetUsages,math::DVec3,mesh::VertexAttributeValues,prelude::*,
    render::{storage::ShaderBuffer,render_resource::{Extent3d,TextureDimension,TextureFormat},view::screenshot::{Screenshot,save_to_disk}},
    window::{PrimaryWindow,PresentMode}};
use global_snow_heightfield_material::{SnowHeightfieldPlugin,snow_heightfield_material,padded_snow_aabb};
use std::{path::PathBuf,time::{Duration,Instant},io::Write};

#[derive(Resource)]
struct Probe{fixture:proof::Fixture,pages:Option<[global_snow_heightfield::SnowHeightfieldPage;2]>,out:PathBuf,started:Instant,first_ready:Option<Instant>,previous:Option<Instant>,
    rows:Vec<(u64,u128,u128)>,frames:u64,requested:usize,paths:Vec<PathBuf>,capture_at:Option<Instant>,initial_area:f64,
    pair_bytes:usize,triangles:usize,diagnostic:bool,finished:bool,matched:bool,stage_at:Option<Instant>,walls:bool,wall_records:usize,grazing:bool}
#[derive(Component)] struct ProbeCamera;
#[derive(Component)] struct ProbeLight;
#[derive(Component)] struct ProbeVariants([Handle<global_snow_heightfield_material::SnowHeightfieldMaterial>;3]);
#[derive(Component)] struct ProbeWallVariants([Handle<global_snow_heightfield_material::SnowContourWallMaterial>;3]);
// Shader diagnostics only: all-zero is a deliberately uniform test texture,
// not an invented authoritative 800m² world receipt. Mixed is actual frost.
const MATCHED_STAGES:[(&str,usize,bool,bool);7]=[
    ("earth-shadow",0,false,true),("zero-shadow",2,true,true),("mixed-shadow",0,true,true),
    ("mixed-no-shadow",0,true,false),("frozen-shadow",1,true,true),
    ("earth-no-shadow",0,false,false),("earth-shadow-repeat",0,false,true),
];

const WALL_STAGES:[(&str,usize,bool,bool);5]=[
    ("mixed-wall-shadow",0,true,true),("mixed-wall-no-shadow",0,true,false),
    ("zero-wall-shadow",2,true,true),("frozen-wall-shadow",1,true,true),
    ("mixed-wall-no-shadow-repeat",0,true,false),
];
/// Read-only geometric opportunity count. No emitted segment or shader
/// record is changed. Each hypothetical span would still need a separate
/// exact per-cell sign guard; a common endpoint is not authorization to merge.
fn report_collinear_potential(records:&[global_snow_heightfield::SnowContourWallRecord]){
    use std::collections::BTreeMap;
    use thaw::{FrostFace,FrostTileKey};
    type Group=(FrostTileKey,u32,[u32;3],FrostFace,u8,u32,bool);
    type Span=(u32,[f32;3],[f32;3]);
    let mut groups:BTreeMap<Group,Vec<Span>>=BTreeMap::new();
    let mut skipped=0usize;
    for r in records {
        let p=r.positive;let z=r.zero;
        let Some((axis,line,side,along))=(if p.face!=z.face{None}else if p.x.abs_diff(z.x)==1&&p.y==z.y{Some((0,p.x.max(z.x),p.x<z.x,p.y))}else if p.y.abs_diff(z.y)==1&&p.x==z.x{Some((1,p.y.max(z.y),p.y<z.y,p.x))}else{None})else{skipped+=1;continue;};
        groups.entry((r.owner_tile,r.source_triangle,r.support,p.face,axis,line,side)).or_default().push((along,r.bary_a,r.bary_b));
    }
    let common=|a:[f32;3],b:[f32;3]|a.into_iter().zip(b).all(|(x,y)|(x-y).abs()<=1e-6);
    let mut joins=0usize;let mut ambiguous=0usize;
    for spans in groups.values_mut(){
        spans.sort_by_key(|s|s.0);
        for (i,pair) in spans.windows(2).enumerate(){
            let (ix,a,b)=pair[0];let (jx,c,d)=pair[1];
            if ix.checked_add(1)!=Some(jx){continue;}
            // Duplicate clipped records in the same canonical edge interval
            // are deliberately not counted as safely coalescible candidates.
            if (i>0&&spans[i-1].0==ix)||(i+2<spans.len()&&spans[i+2].0==jx){ambiguous+=1;continue;}
            if common(a,c)||common(a,d)||common(b,c)||common(b,d){joins+=1;}
        }
    }
    println!("SNOW_HEIGHTFIELD_WALL_COALESCE_DIAGNOSTIC actual_records={} eligible_adjacent_same_support={} hypothetical_geometric_records={} excluded_crossface_or_nonadjacent={} ambiguous_pairs={} groups={} applied=false shader_sign_proof_required=true",records.len(),joins,records.len().saturating_sub(joins),skipped,ambiguous,groups.len());
}
fn wall_records(page:&global_snow_heightfield::SnowHeightfieldPage,mesh:&Mesh,frame:preview_streaming_mesh::LocalFrame)->Result<Vec<global_snow_heightfield_material::SnowContourWallRecord>,String>{
    use global_snow_heightfield_material::{SnowContourWallRecord,MAX_SNOW_CONTOUR_WALL_SEGMENTS};
    let extraction=page.extract_contour_walls(None,MAX_SNOW_CONTOUR_WALL_SEGMENTS)?;
    report_collinear_potential(&extraction.records);
    // Use the identical actual uploaded f32 top mesh support attributes, not
    // a second interpolated terrain representation.
    let Some(VertexAttributeValues::Float32x3(positions))=mesh.attribute(Mesh::ATTRIBUTE_POSITION)else{return Err("missing exact top POSITION".into());};
    let Some(VertexAttributeValues::Float32x2(uvs))=mesh.attribute(Mesh::ATTRIBUTE_UV_0)else{return Err("missing exact top UV0".into());};
    let Some(VertexAttributeValues::Float32x2(normals))=mesh.attribute(Mesh::ATTRIBUTE_UV_1)else{return Err("missing exact top oct normals".into());};
    let mut records=Vec::with_capacity(extraction.records.len());
    for r in extraction.records {
        let ids=r.support.map(|i|i as usize);
        if ids.iter().any(|&i|i>=positions.len()||i>=uvs.len()||i>=normals.len()||i>=page.mesh.vertices.len()){return Err("invalid exact contour support index".into());}
        let positions=ids.map(|i|Vec3::from_array(positions[i]));
        let uv=ids.map(|i|Vec2::from_array(uvs[i]));
        let oct=ids.map(|i|Vec2::from_array(normals[i]));
        let a=Vec3::from_array(r.bary_a);let b=Vec3::from_array(r.bary_b);
        let point=|w:Vec3|positions[0]*w.x+positions[1]*w.y+positions[2]*w.z;
        let normal=ids.iter().map(|&i|frame.vector_to_local(page.mesh.vertices[i].body_normal).as_vec3()).sum::<Vec3>().normalize_or_zero();
        let outward=(point(b)-point(a)).cross(normal).normalize_or_zero();
        let tx=|v:[u32;2]|UVec2::new(v[0],v[1]);
        if page.exact_texel(r.positive_texel[0],r.positive_texel[1]).is_none_or(|v|v==0)||page.exact_texel(r.zero_texel[0],r.zero_texel[1])!=Some(0){return Err("actual contour sign mismatch".into());}
        records.push(SnowContourWallRecord::new(positions,uv,oct,a,b,tx(r.positive_texel),tx(r.zero_texel),outward).ok_or("invalid exact GPU wall record")?);
    }
    Ok(records)
}

fn map_image(images:&mut Assets<Image>,pixel:[u8;4],srgb:bool)->Handle<Image>{
    images.add(Image::new(Extent3d{width:1,height:1,depth_or_array_layers:1},TextureDimension::D2,pixel.to_vec(),
        if srgb{TextureFormat::Rgba8UnormSrgb}else{TextureFormat::Rgba8Unorm},RenderAssetUsages::MAIN_WORLD|RenderAssetUsages::RENDER_WORLD))
}
fn setup(mut commands:Commands,mut meshes:ResMut<Assets<Mesh>>,mut images:ResMut<Assets<Image>>,
    mut earth_materials:ResMut<Assets<StandardMaterial>>,mut snow_materials:ResMut<Assets<global_snow_heightfield_material::SnowHeightfieldMaterial>>,
    mut wall_materials:ResMut<Assets<global_snow_heightfield_material::SnowContourWallMaterial>>,mut buffers:ResMut<Assets<ShaderBuffer>>,
    mut probe:ResMut<Probe>){
    let pages=probe.pages.take().expect("actual fixed paired heightfield pages");let f=&probe.fixture;let mut total_wall_records=0usize;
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
        let records=if probe.walls{wall_records(&page,&snow_mesh,frame).expect("exact bounded contour extraction")}else{Vec::new()};
        total_wall_records+=records.len();
        let mut min=Vec3::splat(f32::INFINITY);let mut max=Vec3::splat(f32::NEG_INFINITY);
        for x in [page.bounds.min_body.x,page.bounds.max_body.x]{for y in [page.bounds.min_body.y,page.bounds.max_body.y]{for z in [page.bounds.min_body.z,page.bounds.max_body.z]{
            let q=frame.body_to_local(DVec3::new(x,y,z)).as_vec3();min=min.min(q);max=max.max(q);
        }}}
        let bounds=bevy::camera::primitives::Aabb::from_min_max(min,max);
        let bounds=padded_snow_aabb(bounds,0.20).expect("conservative displaced bound");
        let make_material=|images:&mut Assets<Image>,snow_materials:&mut Assets<global_snow_heightfield_material::SnowHeightfieldMaterial>,bytes:Vec<u8>|{
            let mask=images.add(Image::new(Extent3d{width:dims[0],height:dims[1],depth_or_array_layers:1},TextureDimension::D2,bytes,
                TextureFormat::R8Unorm,RenderAssetUsages::MAIN_WORLD|RenderAssetUsages::RENDER_WORLD));
            snow_materials.add(snow_heightfield_material(mask,core,page.edge_owns_boundary,page.corner_texels.map(|v|UVec2::new(v[0],v[1])),
                frame.body_to_local(DVec3::ZERO).as_vec3(),0.20,StandardMaterial{base_color:Color::WHITE,perceptual_roughness:0.9,..default()},snow_maps.clone(),body_from_local,origin.as_vec3(),true)
                .expect("real heightfield material"))
        };
        let count=page.texels.len();
        let mixed=make_material(&mut images,&mut snow_materials,page.texels);
        let mut entity=commands.spawn((Name::new("Exact opaque displaced Frost"),Mesh3d(meshes.add(snow_mesh)),MeshMaterial3d(mixed.clone()),Transform::IDENTITY,bounds.clone()));
        if probe.matched {
            let full=make_material(&mut images,&mut snow_materials,vec![255;count]);
            let zero=make_material(&mut images,&mut snow_materials,vec![0;count]);
            let top_variants=[mixed,full,zero];
            entity.insert(ProbeVariants(top_variants.clone()));
            if !records.is_empty(){
                use global_snow_heightfield_material::{snow_contour_wall_buffer,snow_contour_wall_capacity,snow_contour_wall_mesh,snow_contour_wall_material};
                let buffer=buffers.add(snow_contour_wall_buffer(&records).expect("bounded exact wall record buffer"));
                let capacity=snow_contour_wall_capacity(records.len()).expect("bounded wall tier");
                let mesh=meshes.add(snow_contour_wall_mesh(capacity).expect("fixed wall slot mesh"));
                let handles=top_variants.map(|h|wall_materials.add(snow_contour_wall_material(snow_materials.get(&h).expect("same top variant").clone(),buffer.clone())));
                commands.spawn((Name::new("Exact canonical contour sidewall"),Mesh3d(mesh),MeshMaterial3d(handles[0].clone()),ProbeWallVariants(handles),Transform::IDENTITY,Visibility::Hidden,bounds));
                println!("SNOW_HEIGHTFIELD_WALL_PAGE actual_records={} fixed_slots={} buffer_bytes={}",records.len(),capacity,records.len()*global_snow_heightfield_material::SNOW_CONTOUR_WALL_RECORD_BYTES);
            }
        }
    }
    commands.spawn((ProbeCamera,Camera3d::default(),Transform::from_xyz(0.,2.,24.).looking_at(Vec3::ZERO,Vec3::Y)));
    // A real oblique shadow-producing light; inspect the cleared Earth and
    // adjacent positive thin snow under grazing views in the resulting PNGs.
    commands.spawn((ProbeLight,DirectionalLight{illuminance:15_000.,shadow_maps_enabled:true,..default()},
        Transform::from_rotation(Quat::from_euler(EulerRot::XYZ,-0.6,0.7,0.))));
    assert!(!probe.walls||total_wall_records>0,"no actual mixed contour records");probe.wall_records=total_wall_records;
    probe.started=Instant::now();
}
fn surface_eye(f:&proof::Fixture,x:f64,z:f64,height:f64)->Option<Vec3>{
    let dir=f.frame.local_to_body(DVec3::new(x,0.,z)).try_normalize()?;
    let ground=f.terrain.ground_position(dir)?;Some(f.frame.body_to_local(ground+dir*height).as_vec3())
}
fn update(mut commands:Commands,mut p:ResMut<Probe>,mut camera:Single<&mut Transform,With<ProbeCamera>>,
    window:Single<&Window,With<PrimaryWindow>>,mut exit:MessageWriter<AppExit>,
    mut light:Single<&mut DirectionalLight,With<ProbeLight>>,
    mut variants:Query<(&ProbeVariants,&mut MeshMaterial3d<global_snow_heightfield_material::SnowHeightfieldMaterial>,&mut Visibility),Without<ProbeWallVariants>>,
    mut wall_variants:Query<(&ProbeWallVariants,&mut MeshMaterial3d<global_snow_heightfield_material::SnowContourWallMaterial>,&mut Visibility),Without<ProbeVariants>>){
    if p.finished{return;}
    let now=Instant::now();let elapsed=now.duration_since(p.started);
    if elapsed>Duration::from_secs(if p.grazing{160}else if p.matched {65}else{30}){eprintln!("SNOW_HEIGHTFIELD_NATIVE_FAIL capture deadline");p.finished=true;exit.write(AppExit::error());return;}
    // Startup/warmup excluded from the low-overhead app timing; this is a
    // fixture camera orbit, not a production input/authority benchmark.
    if elapsed<Duration::from_secs(4){return;}
    if !window.focused{return;}
    let first=*p.first_ready.get_or_insert(now);let t=now.duration_since(first).as_secs_f64();
    p.frames+=1;
    let dt=p.previous.map_or(0,|prev|now.duration_since(prev).as_nanos());p.previous=Some(now);
    let frame=p.frames;p.rows.push((frame,now.duration_since(first).as_nanos(),dt));
    if p.matched {
        let per_pose=MATCHED_STAGES.len()+if p.walls{WALL_STAGES.len()}else{0};let poses=if p.grazing{7}else{2};let total=per_pose*poses;
        if p.requested==total {
            println!("SNOW_HEIGHTFIELD_MATCHED_CAPTURE_COMPLETE captures={} actual_mixed_area_m2={} resolution={}x{} poses={} contour_walls={} actual_wall_records={} synthetic_uniform_control=true pixels_review_required=true gameplay_receipt_proof=false",p.paths.len(),p.initial_area,window.physical_width(),window.physical_height(),poses,p.walls,p.wall_records);
            p.finished=true;exit.write(AppExit::Success);return;
        }
        let stage=p.requested%per_pose;let with_wall=stage>=MATCHED_STAGES.len();
        let (name,index,show,shadow)=if with_wall{WALL_STAGES[stage-MATCHED_STAGES.len()]}else{MATCHED_STAGES[stage]};
        let pose=p.requested/per_pose;
        // Same immutable camera/light orientation per matched pose. Two
        // different heights test a grazing silhouette and interior coverage.
        if p.stage_at.is_none() {
            let (x,z,h)=match pose {
                0=>(-13.,-11.,3.),1=>(13.,6.,14.),
                // The original five grazing captures: the fixed pose uses
                // their exact scheduled orbit times (not a moving screenshot).
                _=>{let t=[0.8f64,2.7,5.0,7.2,9.5][pose-2];let phase=(t*0.42).min(std::f64::consts::TAU);let (radius,h)=if t<8.{(24.,1.65)}else{(13.,6.)};(phase.cos()*radius,phase.sin()*radius,h)}
            };
            let Some(eye)=surface_eye(&p.fixture,x,z,h)else{eprintln!("SNOW_HEIGHTFIELD_NATIVE_FAIL matched pose");p.finished=true;exit.write(AppExit::error());return;};
            **camera=Transform::from_translation(eye).looking_at(Vec3::new(0.,0.15,0.),Vec3::Y);
            light.shadow_maps_enabled=shadow;
            if variants.iter().count()!=2 {eprintln!("SNOW_HEIGHTFIELD_NATIVE_FAIL missing matched shell pair");p.finished=true;exit.write(AppExit::error());return;}
            for (handles,mut material,mut visibility) in &mut variants {material.0=handles.0[index].clone();*visibility=if show{Visibility::Visible}else{Visibility::Hidden};}
            if p.walls&&wall_variants.iter().count()==0 {eprintln!("SNOW_HEIGHTFIELD_NATIVE_FAIL missing actual contour wall draw entity");p.finished=true;exit.write(AppExit::error());return;}
            // Negative zero/frozen stages deliberately keep wall entity drawn;
            // only the actual shader sign guard may remove all record slots.
            for (handles,mut material,mut visibility) in &mut wall_variants {material.0=handles.0[index].clone();*visibility=if with_wall{Visibility::Visible}else{Visibility::Hidden};}
            p.stage_at=Some(now);p.capture_at=None;
            return;
        }
        if p.capture_at.is_none() && now.duration_since(p.stage_at.unwrap())>=Duration::from_millis(1150) {
            let path=p.out.join(format!("matched-{pose}-{name}.png"));
            commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path.clone()));
            p.paths.push(path);p.capture_at=Some(now);
        } else if p.capture_at.is_some() && p.paths.last().is_some_and(|path|std::fs::metadata(path).is_ok_and(|m|m.is_file()&&m.len()>0)) {
            p.requested+=1;p.stage_at=None;p.capture_at=None;
        }
        return;
    }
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
    let matched=std::env::var("FOREST_HEIGHTFIELD_MATCHED_VISUAL").as_deref()==Ok("1");
    let walls=std::env::var("FOREST_HEIGHTFIELD_CONTOUR_WALL").as_deref()==Ok("1");
    if walls&&!matched{eprintln!("Contour wall fixture requires FOREST_HEIGHTFIELD_MATCHED_VISUAL=1");return AppExit::error();}
    let grazing=std::env::var("FOREST_HEIGHTFIELD_GRAZING_VISUAL").as_deref()==Ok("1");
    if grazing&&!(walls&&matched){eprintln!("Grazing matched suite requires both FOREST_HEIGHTFIELD_MATCHED_VISUAL=1 and FOREST_HEIGHTFIELD_CONTOUR_WALL=1");return AppExit::error();}
    let diagnostic=std::env::var("FOREST_HEIGHTFIELD_GPU_DIAGNOSTIC").as_deref()==Ok("1");
    let asset_root=std::env::var_os("FOREST_HEIGHTFIELD_ASSET_ROOT").map(PathBuf::from).unwrap_or_else(||std::env::current_dir().unwrap().join("assets"));
    let mut app=App::new();app.add_plugins(DefaultPlugins.set(AssetPlugin{file_path:asset_root.to_string_lossy().into_owned(),..default()})
        .set(WindowPlugin{primary_window:Some(Window{title:"E353 isolated heightfield fixture".into(),resolution:(1280,800).into(),present_mode:PresentMode::AutoNoVsync,..default()}),..default()}));
    app.add_plugins(SnowHeightfieldPlugin);
    if diagnostic{app.add_plugins(bevy::render::diagnostic::RenderDiagnosticsPlugin);}
    app.insert_resource(Probe{fixture:f,pages:Some(pages),out,started:Instant::now(),first_ready:None,previous:None,rows:Vec::new(),frames:0,requested:0,paths:Vec::new(),capture_at:None,initial_area:area,pair_bytes,triangles,diagnostic,finished:false,matched,stage_at:None,walls,wall_records:0,grazing})
        .add_systems(Startup,setup).add_systems(Update,update);app.run()
}
