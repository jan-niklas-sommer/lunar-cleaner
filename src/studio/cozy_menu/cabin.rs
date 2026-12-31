//! E347: one detached, menu-owned miniature of the original warm homebase.
//! The existing fieldbook remains the only input/session owner. Never install
//! HomebaseLifePlugin here; this is a single explicit cat and camera.
use super::{Art, BookViewport, FieldState, FieldbookCamera, ForestBookAccess,
    ForestBookLanguage, Page, brand, loading::LoadingScreen, pos};
use bevy::{
    animation::{AnimationPlayer, graph::AnimationNodeIndex},
    camera::{ClearColorConfig, NormalizedRenderTarget, RenderTarget, visibility::{NoFrustumCulling, RenderLayers}},
    core_pipeline::tonemapping::Tonemapping,
    gltf::{Gltf,GltfAssetLabel},
    light::{NotShadowCaster,NotShadowReceiver},
    mesh::VertexAttributeValues,
    prelude::*,
    render::{Extract,ExtractSchedule,Render,RenderApp,RenderSystems,camera::ExtractedCamera,
        render_asset::RenderAssets,render_resource::TextureFormat,sync_world::MainEntity,
        texture::GpuImage,view::ViewTarget},
    ui::{UiTargetCamera,BackgroundGradient,ColorStop,LinearGradient},
    window::PrimaryWindow,
    world_serialization::{WorldAssetRoot,WorldInstance,WorldInstanceSpawner},
};
use std::sync::{Arc,atomic::{AtomicU32,Ordering}};

const CABIN: &str = "forest/claude/infrastructure/base/models/homebase_lod0.glb";
const CAT: &str = "forest/claude/tiere/katze_lod0.glb";
const BASKET: &str = "forest/claude/tiere/koerbchen_lod0.glb";
const FIRE_ATLAS:&str="forest/claude/effekte/kaminfeuer.png";
const LAYER: usize = 60;
const SIZE: UVec2 = UVec2::new(1152,648);
const BED: Vec3 = Vec3::new(0.95,2.8,3.02); // original authored deck + basket anchor
const CLIP: &str = "Schlafen";
const QUIET_POSE: f32 = 1.1;

#[derive(Resource,Default)]
pub(super) struct MenuScene { stage: Option<Stage> }
impl MenuScene {
    pub(super) fn active(&self)->bool { self.stage.is_some() }
}
struct Stage {
    root:Entity, camera:Entity, ui:Entity, photo:Entity, scrim:Entity, logo:Entity, wait:Entity,
    models:[Entity;3], gltf:Handle<Gltf>, home_gltf:Handle<Gltf>, target:Handle<Image>,
    players:Vec<(Entity,AnimationNodeIndex,f32)>, fire:Fire,
    submitted:Arc<AtomicU32>,ready:bool,shown:bool,quiet:Option<bool>,narrow:Option<bool>,scrim_narrow:Option<bool>,next_frame:f64,
}
struct Fire{atlas:Handle<Image>,cards:[Entity;2],cells:Vec<Handle<Mesh>>}
impl Fire{
    fn spawn(world:&mut World,root:Entity)->Self{
        let atlas=world.resource::<AssetServer>().load(FIRE_ATLAS);
        let mat=world.resource_mut::<Assets<StandardMaterial>>().add(StandardMaterial{
            base_color:LinearRgba::rgb(1.35,1.2,1.1).into(),base_color_texture:Some(atlas.clone()),
            alpha_mode:AlphaMode::Blend,unlit:true,double_sided:true,cull_mode:None,..default()
        });
        let cells:Vec<_>=(0..24).map(|i|{
            // Same original 6×4 painted atlas and pivot as the accepted homebase effect.
            let mut mesh=Mesh::from(Rectangle::new(1.,1.)).translated_by(Vec3::Y*0.455);
            if let Some(VertexAttributeValues::Float32x2(uvs))=mesh.attribute_mut(Mesh::ATTRIBUTE_UV_0){
                for uv in uvs{uv[0]=(uv[0]+(i%6)as f32)/6.;uv[1]=(uv[1]+(i/6)as f32)/4.;}
            }
            world.resource_mut::<Assets<Mesh>>().add(mesh)
        }).collect();
        let cards=[(Vec3::new(0.03,2.88,4.24),Vec3::new(1.04,0.96,1.)),(Vec3::new(-0.02,2.86,4.11),Vec3::new(-0.90,0.86,1.))].map(|(at,scale)|{
            world.spawn((Name::new("E347 original painted hearth flame"),ChildOf(root),RenderLayers::layer(LAYER),Visibility::Hidden,
                Mesh3d(cells[0].clone()),MeshMaterial3d(mat.clone()),Transform::from_translation(at).with_scale(scale),
                NotShadowCaster,NotShadowReceiver)).id()
        });
        Self{atlas,cards,cells}
    }
    fn present(&self,world:&mut World,now:f64,quiet:bool){
        for (i,&e) in self.cards.iter().enumerate(){
            let frame=if quiet {8+i*4}else{((now*(if i==0{16.}else{13.})).floor() as usize+i*7)%24};
            if let Some(mut mesh)=world.get_mut::<Mesh3d>(e) && mesh.0!=self.cells[frame]{mesh.0=self.cells[frame].clone();}
        }
    }
}
#[derive(Clone,Copy,Debug)]
pub(super) struct Layout { pub book_offset:Vec2, pub zoom:f32, pub(super) logo:Rect, picture:Rect }
fn rect(origin:Vec2,size:Vec2)->Rect{Rect::from_corners(origin,origin+size)}
fn fit(area:Rect, aspect:f32)->Rect{
    let size=area.size();let w=size.x.min(size.y*aspect).max(0.);
    let wh=Vec2::new(w,w/aspect);
    rect(area.min+(size-wh)*0.5,wh)
}
fn camera_pose(narrow:bool)->Transform{
    // Landscape: cat and hearth intentionally shifted into the right two
    // thirds; portrait: look down so the cat occupies the upper safe strip.
    if narrow{
        Transform::from_xyz(2.15,3.55,1.25).looking_at(Vec3::new(0.95,2.46,3.15),Vec3::Y)
    }else{
        Transform::from_xyz(2.35,3.55,1.25).looking_at(Vec3::new(1.63,3.18,3.72),Vec3::Y)
    }
}
/// Full-bleed 16:9 rendered cabin, aspect-preserving cover. The same book
/// stays in an independently reserved safe zone without framing the scene.
pub(super) fn layout(screen:Vec2,book:Vec2,premium_home:bool)->Layout{
    let s=screen.max(Vec2::ONE);
    let margin=(s.min_element()*0.03).clamp(4.,28.).min(s.min_element()*0.05);
    let narrow=s.x<s.y*1.35;
    let (book_box,logo)=if !narrow{
        let col=(s.x*0.43).min(s.y*0.68);
        let width=(col-2.*margin).max(1.);
        let title_h=if premium_home{(s.y*0.28).min(260.)}else{(s.y*0.18).min(210.)};
        let logo=fit(rect(Vec2::splat(margin),Vec2::new(width,title_h)),2.);
        let book_box=rect(Vec2::new(margin,title_h+margin*1.5),
            Vec2::new(width,(s.y-title_h-2.5*margin).max(1.)));
        (book_box,logo)
    }else{
        let top=s.y*0.42;
        let logo=fit(rect(Vec2::splat(margin),Vec2::new(s.x*0.42,s.y*0.13)),2.);
        let book_box=rect(Vec2::new(margin,top),Vec2::new((s.x-2.*margin).max(1.),(s.y-top-margin).max(1.)));
        (book_box,logo)
    };
    let zoom=(book_box.size().x/book.x).min(book_box.size().y/book.y).clamp(0.001,2.4);
    let extent=book*zoom;
    let book_offset=book_box.min+(book_box.size()-extent)*0.5+(extent-book)*0.5;
    let source=SIZE.as_vec2();let cover=(s.x/source.x).max(s.y/source.y);
    let full=source*cover;
    let offset=(s-full)*Vec2::new(if narrow{0.52}else{0.57},0.58);
    Layout{book_offset,zoom,logo,picture:rect(offset,full)}
}
fn home_scrim(narrow:bool)->BackgroundGradient{
    let tone=|alpha|Color::srgba(0.047,0.114,0.133,alpha);
    let stops=if narrow{vec![ColorStop::new(tone(0.88),percent(0)),ColorStop::new(tone(0.72),percent(45)),
        ColorStop::new(tone(0.),percent(70)),ColorStop::new(tone(0.),percent(100))]}
    else{vec![ColorStop::new(tone(0.87),percent(0)),ColorStop::new(tone(0.62),percent(24)),
        ColorStop::new(tone(0.17),percent(44)),ColorStop::new(tone(0.),percent(57)),ColorStop::new(tone(0.),percent(100))]};
    let angle=if narrow{LinearGradient::TO_TOP}else{LinearGradient::TO_RIGHT};
    LinearGradient::new(angle,stops).into()
}
fn requested(state:&FieldState, access:Option<&ForestBookAccess>, loading:Option<&LoadingScreen>)->bool{
    !state.is_hidden() && access.is_some_and(|a| !a.can_leave&&!a.busy)
        && !loading.is_some_and(LoadingScreen::blocks_input)
        && !matches!(state.page,Page::Pause|Page::Shop|Page::Journal|Page::Industry|Page::Camp|Page::SplitReassign)
}
pub(super) fn install(app:&mut App){
    // Isolated UI-only examples without native access do not request the set.
    if app.get_sub_app(RenderApp).is_none(){return;}
    app.init_resource::<MenuScene>()
        .add_systems(PostUpdate,sync.before(bevy::transform::TransformSystems::Propagate)
            .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate)
            .before(bevy::camera::CameraUpdateSystems)
            .before(bevy::ui::UiSystems::Prepare));
    if let Some(render)=app.get_sub_app_mut(RenderApp){
        render.add_systems(ExtractSchedule,extract)
            .add_systems(Render,submitted.after(RenderSystems::Render).before(RenderSystems::Cleanup));
    }
}
fn spawn(world:&mut World,ui_camera:Entity)->Stage{
    let server=world.resource::<AssetServer>().clone();
    let target=world.resource_mut::<Assets<Image>>().add(Image::new_target_texture(
        SIZE.x,SIZE.y,TextureFormat::Rgba8UnormSrgb,None));
    let layer=RenderLayers::layer(LAYER);
    let root=world.spawn((Name::new("E347 menu cabin / detached"),Transform::IDENTITY,Visibility::Inherited,layer.clone())).id();
    // Camera is a child, not a GlobalCamera, has no listener/HUD/pilot, and
    // renders only this private layer into a bounded reusable image.
    let camera=world.spawn((Name::new("E347 offscreen fireplace portrait"),ChildOf(root),Camera3d::default(),
        Camera{order:-50,is_active:false,clear_color:ClearColorConfig::Custom(brand::EDGE),..default()},
        RenderTarget::Image(target.clone().into()),Tonemapping::TonyMcMapface,
        Projection::Perspective(PerspectiveProjection{fov:55_f32.to_radians(),near:0.06,far:28.,..default()}),
        layer.clone(),camera_pose(false),
        AmbientLight{color:Color::srgb(0.93,0.93,1.),brightness:44.,..default()},
        Msaa::Off)).id();
    // Exactly one warm shadow-casting practical and a cool window accent.
    for (name,at,color,power,range,shadow) in [
        ("Hearth key",Vec3::new(0.,3.30,3.72),Color::srgb(1.,0.66,0.38),3600.,5.2,true),
        ("Window bounce",Vec3::new(-2.8,4.52,2.7),Color::srgb(0.50,0.76,1.),1550.,6.0,false),
        ("Soft interior fill",Vec3::new(2.1,4.6,1.9),Color::srgb(1.,0.90,0.73),1050.,5.4,false),
    ] {
        world.spawn((Name::new(name),ChildOf(root),layer.clone(),Transform::from_translation(at),
            PointLight{color,intensity:power,range,radius:0.22,shadow_maps_enabled:shadow,..default()}));
    }
    // Existing homebase tour's cushion(BED) is 0.062m above the authored floor.
    let models=[(CABIN,Vec3::ZERO),(BASKET,BED),(CAT,BED+Vec3::Y*0.062)].map(|(asset,at)|
        world.spawn((Name::new(asset),ChildOf(root),Transform::from_translation(at),layer.clone(),Visibility::Hidden,
            WorldAssetRoot(server.load(GltfAssetLabel::Scene(0).from_asset(asset))))).id());
    let fire=Fire::spawn(world,root);
    let a=world.resource::<Art>();
    let (logo_image,font)=(a.img("alw-logo"),a.font(17.,false));
    let ui=world.spawn((Name::new("E347 full-bleed backdrop"),UiTargetCamera(ui_camera),GlobalZIndex(-100),
        Node{width:percent(100),height:percent(100),overflow:Overflow::clip(),..default()},
        BackgroundColor(brand::EDGE),Pickable::IGNORE)).id();
    // Spawn in compositing order. The entire camera texture is the world
    // background, never a framed snapshot; the opaque matte stays only until
    // real submission. The logo and independent fieldbook stay on top.
    let photo=world.spawn((ChildOf(ui),ImageNode::new(target.clone()),Visibility::Hidden,pos(0.,0.,1.,1.),Pickable::IGNORE)).id();
    let scrim=world.spawn((Name::new("E347 cinematic readability fade"),ChildOf(ui),Pickable::IGNORE,
        Node{position_type:PositionType::Absolute,width:percent(100.),height:percent(100.),..default()},
        home_scrim(false))).id();
    let logo=world.spawn((Name::new("A Little Warmer approved logo"),ChildOf(ui),logo_image,pos(0.,0.,1.,1.),Pickable::IGNORE)).id();
    let wait=world.spawn((ChildOf(ui),Text::new(""),font,TextColor(brand::CREAM),TextLayout::justify(Justify::Center),
        pos(0.,0.,1.,1.),Pickable::IGNORE)).id();
    Stage{root,camera,ui,photo,scrim,logo,wait,models,gltf:server.load(CAT),home_gltf:server.load(CABIN),target,players:vec![],fire,
        submitted:Arc::new(AtomicU32::new(0)),ready:false,shown:false,quiet:None,narrow:None,scrim_narrow:None,next_frame:0.}
}

fn clear(world:&mut World,stage:Stage){
    // This is an exclusive schedule phase after SpawnScene; the exact owned
    // hierarchy is retired, not queried by a broad homebase/scene predicate.
    let _=world.despawn(stage.ui);
    let _=world.despawn(stage.root);
    world.resource_mut::<Assets<Image>>().remove(stage.target.id());
}
fn prepare(world:&mut World,stage:&mut Stage)->bool{
    if !world.resource::<AssetServer>().is_loaded_with_dependencies(stage.fire.atlas.id()){return false;}
    let spawner=world.resource::<WorldInstanceSpawner>();
    if !stage.models.iter().all(|e|{
        world.get::<WorldAssetRoot>(*e).is_some_and(|r|world.resource::<AssetServer>().is_loaded_with_dependencies(r.0.id()))
            &&world.get::<WorldInstance>(*e).is_some_and(|i|spawner.instance_is_ready(**i))
    }){return false;}
    let gltfs=world.resource::<Assets<Gltf>>();
    let Some(clip)=gltfs.get(&stage.gltf).and_then(|g|g.named_animations.get(CLIP)).cloned() else{return false;};
    let Some(ambient)=gltfs.get(&stage.home_gltf).and_then(|g|g.named_animations.get("Leben")).cloned() else{return false;};
    let mut groups=Vec::new();
    for root in stage.models {
        let mut stack=vec![root];let mut nodes=vec![];
        while let Some(e)=stack.pop(){
            if nodes.len()>=4096||world.get_entity(e).is_err(){return false;}
            nodes.push(e);
            if let Some(children)=world.get::<Children>(e){stack.extend(children.iter());}
        }
        if !nodes.iter().any(|e|world.get::<Mesh3d>(*e).is_some()){return false;}
        groups.push(nodes);
    }
    let cat:Vec<_>=groups[2].iter().copied().filter(|e|world.get::<AnimationPlayer>(*e).is_some()).collect();
    let house:Vec<_>=groups[0].iter().copied().filter(|e|world.get::<AnimationPlayer>(*e).is_some()).collect();
    if cat.is_empty()||house.is_empty(){return false;}
    // "Leben" is the actual decorative 12s clip (never play "Fortschritt", the gameplay globe).
    for (actors,source,pose) in [(cat,clip,QUIET_POSE),(house,ambient,0.4)]{
        let (graph,indices)=AnimationGraph::from_clips([source]);
        let graph=world.resource_mut::<Assets<AnimationGraph>>().add(graph);
        let idx=indices[0];
        for e in actors{
            let mut item=world.entity_mut(e);
            item.insert(AnimationGraphHandle(graph.clone()));
            let mut player=item.get_mut::<AnimationPlayer>().expect("validated owned animation player");
            player.play(idx).repeat().set_seek_time(pose).pause();
            stage.players.push((e,idx,pose));
        }
    }
    for (i,nodes) in groups.into_iter().enumerate(){
        for e in nodes{
            let mut item=world.entity_mut(e);
            item.insert(RenderLayers::layer(LAYER));
            // Authored standing bounds do not contain the fully curled cat.
            if i==2&&item.contains::<Mesh3d>() {item.insert(NoFrustumCulling);}
            // Imported COL_ meshes are authored collision-only; they aren't
            // stage-visible material or usable collision in the menu.
            if item.get::<Name>().is_some_and(|n|n.as_str().starts_with("COL_")||n.as_str().starts_with("Kaminfeuer_Flamme_")){
                // Replace only actual solid preview flame nodes by the original painted effect.
                item.insert(Visibility::Hidden);
            }
        }
    }
    for root in stage.models {world.entity_mut(root).insert(Visibility::Inherited);}
    for e in stage.fire.cards{world.entity_mut(e).insert(Visibility::Inherited);}
    stage.ready=true;
    true
}
fn set_pos(world:&mut World,e:Entity,r:Rect){
    if let Some(mut n)=world.get_mut::<Node>(e){
        let wanted=(px(r.min.x),px(r.min.y),px(r.size().x),px(r.size().y));
        if n.position_type!=PositionType::Absolute{n.position_type=PositionType::Absolute;}
        if (n.left,n.top,n.width,n.height)!=wanted{(n.left,n.top,n.width,n.height)=wanted;}
    }
}
fn sync(world:&mut World){
    let wants=world.get_resource::<FieldState>().is_some_and(|s|requested(s,world.get_resource::<ForestBookAccess>(),world.get_resource::<LoadingScreen>()));
    let ui_camera={
        let mut q=world.query_filtered::<Entity,With<FieldbookCamera>>();
        q.single(world).ok()
    };
    if !world.contains_resource::<Assets<Image>>()||!world.contains_resource::<Art>(){return;}
    world.resource_scope(|world,mut menu:Mut<MenuScene>|{
        if !wants||ui_camera.is_none(){
            if let Some(stage)=menu.stage.take(){clear(world,stage);}
            return;
        }
        let stage=menu.stage.get_or_insert_with(||spawn(world,ui_camera.expect("exact fieldbook camera")));
        if !stage.ready {prepare(world,stage);}
        let quiet=world.resource::<FieldState>().quiet;
        if stage.ready&&stage.quiet!=Some(quiet){
            stage.quiet=Some(quiet);
            // Change animation once, never change the user's setting or clock.
            for &(e,idx,pose) in &stage.players{
                if let Some(mut p)=world.get_mut::<AnimationPlayer>(e) && let Some(a)=p.animation_mut(idx){
                    if quiet{a.pause().set_seek_time(pose);}else{a.resume();}
                }
            }
            stage.submitted.store(0,Ordering::Release);
        }
        let wh=world.resource::<BookViewport>().0.or_else(||{
            let mut q=world.query_filtered::<&Window,With<PrimaryWindow>>();
            q.single(world).ok().map(|w|Vec2::new(w.width(),w.height()))
        });
        let Some(size)=wh else{return};
        let size=size/world.resource::<UiScale>().0.max(0.01);
        let premium_home=world.resource::<FieldState>().page==Page::Home;
        let l=layout(size,Vec2::new(600.,704.),premium_home);
        let narrow=size.x<size.y*1.35;
        if stage.scrim_narrow!=Some(narrow){
            stage.scrim_narrow=Some(narrow);
            if let Some(mut gradient)=world.get_mut::<BackgroundGradient>(stage.scrim){gradient.set_if_neq(home_scrim(narrow));}
        }
        if let Some(mut v)=world.get_mut::<Visibility>(stage.scrim){
            v.set_if_neq(if premium_home{Visibility::Inherited}else{Visibility::Hidden});
        }
        if stage.narrow!=Some(narrow){
            stage.narrow=Some(narrow);
            if let Some(mut v)=world.get_mut::<Transform>(stage.camera){v.set_if_neq(camera_pose(narrow));}
            stage.submitted.store(0,Ordering::Release);
        }
        let now=world.resource::<Time<Real>>().elapsed_secs_f64();
        let painted=stage.submitted.load(Ordering::Acquire)>=2;
        stage.shown|=painted;
        // A quiet menu caches the actual composed frame and shuts off camera
        // rendering. The animated menu is capped at 30 updates/sec.
        let render=stage.ready&&(!painted||(!quiet&&now>=stage.next_frame));
        if render {stage.next_frame=now+1./30.;stage.fire.present(world,now,quiet);}
        if let Some(mut cam)=world.get_mut::<Camera>(stage.camera){if cam.is_active!=render{cam.is_active=render;}}
        set_pos(world,stage.logo,l.logo);
        set_pos(world,stage.photo,l.picture);
        if let Some(mut v)=world.get_mut::<Visibility>(stage.photo){v.set_if_neq(if stage.shown{Visibility::Inherited}else{Visibility::Hidden});}
        let wait=rect(Vec2::new(size.x*0.49,size.y*0.34),Vec2::new(size.x*0.49,28.));
        set_pos(world,stage.wait,wait);
        if let Some(mut v)=world.get_mut::<Visibility>(stage.wait){v.set_if_neq(if stage.shown{Visibility::Hidden}else{Visibility::Inherited});}
        let lang=world.get_resource::<ForestBookLanguage>().map_or(crate::locale::Language::De,|l|l.0);
        let label=lang.text("Ein warmer Platz wartet auf dich.","A warm place is waiting for you.");
        if let Some(mut t)=world.get_mut::<Text>(stage.wait) && t.0!=label{t.0=label.to_owned();}
    });
}
// A render submission witness is separate from asynchronous CPU asset load.
// Never switch the menu image to the zero-initialized texture merely because
// a WorldInstance is ready. This is not a GPU readback/native acceptance.
#[derive(Resource)]
struct Shot{camera:Entity,target:AssetId<Image>,receipt:Arc<AtomicU32>}
fn extract(mut c:Commands,menu:Extract<Res<MenuScene>>){
    if let Some(stage)=menu.stage.as_ref().filter(|s|s.ready){
        c.insert_resource(Shot{camera:stage.camera,target:stage.target.id(),receipt:stage.submitted.clone()});
    }else{c.remove_resource::<Shot>();}
}
fn submitted(shot:Option<Res<Shot>>,views:Query<(&MainEntity,&ExtractedCamera,&ViewTarget)>,
    images:Res<RenderAssets<GpuImage>>){
    let Some(s)=shot else{return;};
    if images.get(s.target).is_some()&&views.iter().any(|(main,c,_)|
        main.id()==s.camera&&matches!(c.target.as_ref(),Some(NormalizedRenderTarget::Image(t)) if t.handle.id()==s.target)){
        let _=s.receipt.fetch_update(Ordering::AcqRel,Ordering::Relaxed,|n|Some(n.saturating_add(1).min(2)));
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn book_cat_and_logo_never_overlap(){
        let book=Vec2::new(600.,704.);
        for s in [Vec2::new(1280.,720.),Vec2::new(1920.,1080.),Vec2::new(3440.,1440.),Vec2::new(720.,1280.),Vec2::new(800.,600.)]{
            let l=layout(s,book,true);
            let actual=rect(l.book_offset+(book-book*l.zoom)*0.5,book*l.zoom);
            for r in [actual,l.logo]{assert!(r.min.cmpge(Vec2::splat(-0.02)).all()&&r.max.cmple(s+Vec2::splat(0.02)).all());}
            let no_overlap=|a:Rect,b:Rect|a.max.x<=b.min.x+0.02||b.max.x<=a.min.x+0.02||a.max.y<=b.min.y+0.02||b.max.y<=a.min.y+0.02;
            assert!(no_overlap(actual,l.logo));
            assert!(l.picture.min.cmple(Vec2::splat(0.02)).all()&&l.picture.max.cmpge(s-Vec2::splat(0.02)).all());
            assert!((l.picture.width()/l.picture.height()-16./9.).abs()<1e-4);
            // Authored camera projection witnesses (bounds/occlusion remain native gates).
            let uv=if s.x<s.y*1.35{Vec2::new(0.518,0.32)}else{Vec2::new(0.713,0.59)};
            let cat=l.picture.min+l.picture.size()*uv;
            assert!(cat.cmpge(Vec2::ZERO).all()&&cat.cmple(s).all());
            assert!(!actual.contains(cat));
        }
    }
    #[test]fn menu_set_never_requested_during_play_or_without_authority(){
        let mut access=ForestBookAccess::default();let mut state=FieldState::default();
        assert!(!requested(&state,None,None));assert!(requested(&state,Some(&access),None));
        access.busy=true;assert!(!requested(&state,Some(&access),None));access.busy=false;
        access.can_leave=true;assert!(!requested(&state,Some(&access),None));access.can_leave=false;
        state.hide_for_gameplay();assert!(!requested(&state,Some(&access),None));
    }
}
