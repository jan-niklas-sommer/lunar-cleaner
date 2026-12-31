//! One optional, native ALW menu pointer. This is presentation only: the
//! existing book/map/garage, capture and pointer-input owners are untouched.
//! No drawn cursor entity, mouse-position override, grip state or reticle.
use super::{NativeMapFrame, cozy_menu, fleet};
use bevy::{
    asset::RenderAssetUsages,
    image::ImageLoaderSettings,
    prelude::*,
    render::render_resource::{TextureDimension, TextureFormat},
    window::{CursorGrabMode, CursorIcon, CursorOptions, CursorSystems, CustomCursor, CustomCursorImage, PrimaryWindow},
};

#[derive(Clone,Copy,Debug)]
struct FlameSpec {path:&'static str,size:u16,hotspot:(u16,u16)}
// Add only individually accepted exact PNG + measured hotspot pairs. The
// unapproved WIP art bank never enters the native asset load. One immutable
// handle per size: Bevy 0.20.1's Winit cursor cache key omits the hotspot.
const APPROVED_FLAMES:&[FlameSpec]=&[
    FlameSpec{path:"ui/alw/cursor/flame-32.png",size:32,hotspot:(1,2)},
    FlameSpec{path:"ui/alw/cursor/flame-48.png",size:48,hotspot:(2,2)},
    FlameSpec{path:"ui/alw/cursor/flame-64.png",size:64,hotspot:(3,3)},
];
fn valid_spec(spec:FlameSpec)->bool{
    let path=match spec.size{32=>"ui/alw/cursor/flame-32.png",48=>"ui/alw/cursor/flame-48.png",64=>"ui/alw/cursor/flame-64.png",_=>return false};
    spec.path==path&&spec.hotspot.0<spec.size&&spec.hotspot.1<spec.size
}
fn valid_image(spec:FlameSpec,image:&Image)->bool{
    if !valid_spec(spec){return false;}
    let d=&image.texture_descriptor;let n=usize::from(spec.size);
    if d.dimension!=TextureDimension::D2||d.size.width!=u32::from(spec.size)
        ||d.size.height!=u32::from(spec.size)||d.size.depth_or_array_layers!=1
        ||!matches!(d.format,TextureFormat::Rgba8Unorm|TextureFormat::Rgba8UnormSrgb){return false;}
    // Native Winit RGBA requirement; the approved actual pointer tip is not
    // a transparent padding pixel. No image upload is needed to read this.
    let tip=(usize::from(spec.hotspot.1)*n+usize::from(spec.hotspot.0))*4+3;
    image.data.as_ref().is_some_and(|data|data.len()==n*n*4&&data[tip]>=128)
}
#[derive(Resource,Default)]
struct FlameArt(Vec<(FlameSpec,Handle<Image>)>);
fn load_flame(mut art:ResMut<FlameArt>,server:Option<Res<AssetServer>>){
    // Windows is the verified native backend for this first static pointer.
    // Unverified platforms, or builds without accepted art, keep their icon.
    if !cfg!(target_os="windows"){return;}
    let Some(server)=server else{return;};
    for &spec in APPROVED_FLAMES {
        if !valid_spec(spec)||art.0.iter().any(|(s,_)|s.size==spec.size){continue;}
        let handle=server.load_builder().with_settings(|s:&mut ImageLoaderSettings|{
            s.asset_usage=RenderAssetUsages::MAIN_WORLD;
        }).load(spec.path);
        art.0.push((spec,handle));
    }
}
fn target_size(scale:f32)->Option<f32>{
    (scale.is_finite()&&scale>0.).then(||(32.*scale).clamp(32.,64.))
}
fn menu_pointer_eligible(supported:bool,ui_open:bool,loading_blocks_input:bool,focused:bool,opts:&CursorOptions)->bool{
    supported&&ui_open&&!loading_blocks_input&&focused&&opts.visible&&opts.hit_test&&opts.grab_mode==CursorGrabMode::None
}
fn desired_cursor(art:&FlameArt,images:Option<&Assets<Image>>,scale:f32)->Option<CursorIcon>{
    let target=target_size(scale)?;let images=images?;
    let (spec,handle)=art.0.iter().filter(|(spec,handle)|images.get(handle).is_some_and(|im|valid_image(*spec,im)))
        .min_by(|(a,_),(b,_)|{
            (f32::from(a.size)-target).abs().total_cmp(&(f32::from(b.size)-target).abs())
                .then_with(||a.size.cmp(&b.size))
        })?;
    Some(CursorIcon::Custom(CustomCursor::Image(CustomCursorImage{
        handle:handle.clone(),hotspot:spec.hotspot,..default()
    })))
}
#[derive(Clone)]
struct Lease{window:Entity,previous:Option<CursorIcon>,applied:CursorIcon}
#[derive(Default)]
struct CursorLease(Option<Lease>,Option<Entity>); // second field: ceded to another icon owner until menu closes
enum CursorChange { Set(CursorIcon), Remove }
impl CursorLease {
    fn release(&mut self,current:Option<&CursorIcon>)->Option<CursorChange>{
        self.1=None;let lease=self.0.take()?;
        // Never undo a subsequent pointer set by another actual owner.
        if current!=Some(&lease.applied){return None;}
        Some(match lease.previous{Some(icon)=>CursorChange::Set(icon),None=>CursorChange::Remove})
    }
    fn update(&mut self,window:Entity,current:Option<&CursorIcon>,desired:Option<CursorIcon>)->Option<CursorChange>{
        if desired.is_none(){return self.release(current);}
        if self.1==Some(window){return None;}
        self.1=None;
        if let Some(lease)=self.0.as_mut(){
            // Caller releases a replaced window separately. If another
            // system took the existing component, cede it for the rest of
            // this menu activation instead of swapping the OS cursor every
            // frame with a different owner. Capture/focus loss resets it.
            if lease.window!=window||current!=Some(&lease.applied){self.0=None;self.1=Some(window);return None;}
            if let Some(icon)=desired{
                if icon!=lease.applied{lease.applied=icon.clone();return Some(CursorChange::Set(icon));}
                return None;
            }
            return self.release(current);
        }
        let icon=desired?;
        // A non-default existing icon may be a real text/cursor owner.
        if current.is_some_and(|c|*c!=CursorIcon::default()){return None;}
        self.0=Some(Lease{window,previous:current.cloned(),applied:icon.clone()});
        Some(CursorChange::Set(icon))
    }
}
fn apply_change(c:&mut Commands,e:Entity,change:Option<CursorChange>){
    match change{
        Some(CursorChange::Set(icon))=>{c.entity(e).insert(icon);}
        // Bevy's native removal observer restores the actual system default.
        Some(CursorChange::Remove)=>{c.entity(e).remove::<CursorIcon>();}
        None=>{}
    }
}
fn sync_flame(
    mut c:Commands,mut lease:Local<CursorLease>,art:Res<FlameArt>,images:Option<Res<Assets<Image>>>,
    book:Option<Res<cozy_menu::FieldState>>,map:Option<Res<NativeMapFrame>>,fleet:Option<Res<fleet::Fleet>>,
    loading:Option<Res<cozy_menu::loading::LoadingScreen>>,
    picking_owner:Option<Res<bevy::picking::cursor::DefaultCursor>>,
    windows:Query<(Entity,&Window,&CursorOptions,Option<&CursorIcon>,Has<PrimaryWindow>)>,
){
    if art.0.is_empty()&&lease.0.is_none(){return;}
    // Existing UI state, not inferred from mouse movement, guessed screen
    // names or keyboard focus. Loading/uncaptured world do not get a flame.
    let ui_open=book.as_deref().is_some_and(|b|!b.is_hidden())
        ||map.as_deref().is_some_and(|m|m.decision.open)
        ||fleet.as_deref().is_some_and(|f|f.garage_open());
    let mut primaries=windows.iter().filter(|(_,_,_,_,p)|*p);
    let primary=primaries.next().filter(|_|primaries.next().is_none());
    let primary_entity=primary.as_ref().map(|(e,_,_,_,_)|*e);
    if let Some(old)=lease.0.as_ref().map(|l|l.window).filter(|e|Some(*e)!=primary_entity){
        let current=windows.get(old).ok().and_then(|(_,_,_,icon,_)|icon);
        let change=lease.release(current);apply_change(&mut c,old,change);
    }
    let Some((entity,window,opts,current,_))=primary else{return;};
    // A future Bevy Picking CursorIconPlugin owns its own default/hover
    // cursor. Do not fight that owner or cause repeated native updates.
    let eligible=menu_pointer_eligible(cfg!(target_os="windows")&&picking_owner.is_none(),ui_open,
        loading.as_deref().is_some_and(cozy_menu::loading::LoadingScreen::blocks_input),window.focused,opts);
    // Static flame also honours reduced motion: there is no timer, atlas
    // animation or hover poll that swaps the image every frame.
    let desired=eligible.then(||desired_cursor(&art,images.as_deref(),window.scale_factor())).flatten();
    let change=lease.update(entity,current,desired);apply_change(&mut c,entity,change);
}
pub(super) fn install(app:&mut App){
    app.init_resource::<FlameArt>()
        .add_systems(Startup,load_flame)
        // Read the final existing CursorOptions after menu/map/input systems.
        // The native backend observes this component in that same Last pass.
        .add_systems(Last,sync_flame.before(CursorSystems::Update));
}

#[cfg(test)]
mod tests{
    use super::*;
    use bevy::render::render_resource::Extent3d;
    #[test]
    fn exact_menu_capture_and_focus_gate_never_changes_cursor_options(){
        let mut opts=CursorOptions::default();
        assert!(menu_pointer_eligible(true,true,false,true,&opts));
        for (sup,ui,loading,focus) in [(false,true,false,true),(true,false,false,true),(true,true,true,true),(true,true,false,false)]{
            assert!(!menu_pointer_eligible(sup,ui,loading,focus,&opts));
        }
        opts.visible=false;assert!(!menu_pointer_eligible(true,true,false,true,&opts));
        opts.visible=true;opts.grab_mode=CursorGrabMode::Locked;
        assert!(!menu_pointer_eligible(true,true,false,true,&opts));
        opts.grab_mode=CursorGrabMode::Confined;assert!(!menu_pointer_eligible(true,true,false,true,&opts));
        opts.grab_mode=CursorGrabMode::None;opts.hit_test=false;
        assert!(!menu_pointer_eligible(true,true,false,true,&opts));
    }
    fn example_spec(size:u16,hotspot:(u16,u16))->FlameSpec{
        FlameSpec{path:match size{32=>"ui/alw/cursor/flame-32.png",48=>"ui/alw/cursor/flame-48.png",_=>"ui/alw/cursor/flame-64.png"},size,hotspot}
    }
    fn rgba(spec:FlameSpec)->Image{
        let n=usize::from(spec.size);let mut data=vec![0;n*n*4];
        data[(usize::from(spec.hotspot.1)*n+usize::from(spec.hotspot.0))*4+3]=255;
        Image::new(Extent3d{width:n as u32,height:n as u32,depth_or_array_layers:1},TextureDimension::D2,data,
            TextureFormat::Rgba8UnormSrgb,RenderAssetUsages::MAIN_WORLD)
    }
    #[test]
    fn actual_ready_dimensions_dpi_and_hotspot_not_guesswork(){
        let mut images=Assets::<Image>::default();let mut art=FlameArt::default();
        assert!(desired_cursor(&art,Some(&images),1.).is_none());
        assert_eq!(APPROVED_FLAMES.iter().map(|s|(s.size,s.hotspot)).collect::<Vec<_>>(),vec![(32,(1,2)),(48,(2,2)),(64,(3,3))]);
        for &spec in APPROVED_FLAMES{
            let image=rgba(spec);assert!(valid_image(spec,&image));
            let handle=images.add(image);art.0.push((spec,handle));
        }
        for (scale,index) in [(1.,0),(1.5,1),(2.,2),(2.5,2)]{
            let Some(CursorIcon::Custom(CustomCursor::Image(c)))=desired_cursor(&art,Some(&images),scale)else{panic!("expected actual loaded cursor")};
            assert_eq!(c.handle,art.0[index].1);assert_eq!(c.hotspot,art.0[index].0.hotspot);
        }
        assert!(desired_cursor(&art,Some(&images),f32::NAN).is_none());
        let spec=art.0[0].0;let mut image=rgba(spec);image.data.as_mut().unwrap().fill(0);
        assert!(!valid_image(spec,&image));
        let tip=(usize::from(spec.hotspot.1)*usize::from(spec.size)+usize::from(spec.hotspot.0))*4+3;
        image.data.as_mut().unwrap()[tip]=127;assert!(!valid_image(spec,&image));
        image.data.as_mut().unwrap()[tip]=128;assert!(valid_image(spec,&image));
        assert!(!valid_spec(example_spec(32,(32,0))));
        assert!(!valid_spec(FlameSpec{path:"foreign.png",..spec}));
        images.remove(art.0[2].1.id());
        let Some(CursorIcon::Custom(CustomCursor::Image(c)))=desired_cursor(&art,Some(&images),2.)else{panic!("ready fallback")};
        assert_eq!(c.handle,art.0[1].1);
    }
    #[test]
    fn capture_or_missing_art_restores_previous_without_foreign_override(){
        let mut w=World::new();let entity=w.spawn_empty().id();
        let mut images=Assets::<Image>::default();let spec=example_spec(32,(2,3));
        let art=FlameArt(vec![(spec,images.add(rgba(spec)))]);
        let icon=desired_cursor(&art,Some(&images),1.).unwrap();let normal=CursorIcon::default();
        let mut lease=CursorLease::default();
        assert!(matches!(lease.update(entity,None,Some(icon.clone())),Some(CursorChange::Set(_))));
        assert!(lease.update(entity,Some(&icon),Some(icon.clone())).is_none());
        assert!(matches!(lease.update(entity,Some(&icon),None),Some(CursorChange::Remove)));
        assert!(matches!(lease.update(entity,Some(&normal),Some(icon.clone())),Some(CursorChange::Set(_))));
        assert!(matches!(lease.update(entity,Some(&icon),None),Some(CursorChange::Set(c)) if c==normal));
        assert!(matches!(lease.update(entity,None,Some(icon.clone())),Some(CursorChange::Set(_))));
        assert!(lease.update(entity,Some(&normal),Some(icon.clone())).is_none());
        assert!(lease.update(entity,Some(&normal),Some(icon.clone())).is_none());
        assert!(lease.0.is_none());
        assert!(lease.update(entity,Some(&normal),None).is_none());
        assert!(matches!(lease.update(entity,Some(&normal),Some(icon)),Some(CursorChange::Set(_))));
    }
}
