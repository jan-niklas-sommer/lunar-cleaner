//! E292: presentation-only local split, one actual world and Pilot rebase.
//! The existing owner provides confirmed body/equipment/balance. No second
//! App, simulation, listener, sky/weather owner or independently guessed pose.
use super::*;
use bevy::{
    camera::{Hdr,Exposure,Viewport,RenderTarget,ClearColorConfig,visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,light::Skybox,pbr::{DistanceFog,FogFalloff},post_process::bloom::Bloom,
    ecs::world::EntityWorldMut,render::view::{ColorGrading,Msaa},ui::UiTargetCamera,window::WindowRef,
};
use global_player_avatar::{GlobalPlayerAvatar,HOST_BODY_ASSET,GUEST_BODY_ASSET};
use cozy_hud::brand;
use control_settings::{BindingDevice,ControlAction as A,ControlSettings};
use crate::locale::Language;
use std::collections::{BTreeMap,BTreeSet};

const HOST_BODY_LAYER:usize=51;    // visible only to P2
const PARTNER_BODY_LAYER:usize=52; // visible only to P1
const PRIMARY_EGO_LAYER:usize=53;  // existing first-person hands/tools
use crate::split_observers::{PRIMARY_ROAD_LAYER,PARTNER_ROAD_LAYER};
const SPLIT_LAYERS:[usize;5]=[HOST_BODY_LAYER,PARTNER_BODY_LAYER,PRIMARY_EGO_LAYER,PRIMARY_ROAD_LAYER,PARTNER_ROAD_LAYER];
const MAX_LAYER_NODES:usize=32_768;

#[derive(Component)]
pub(super) struct SplitPartnerCamera;
pub(super) struct SplitPartnerView<'a>{
    pub identity:replica::WorldIdentity,
    pub binding:transport::SessionBinding,
    pub source:u64,
    pub pose:transport::BodyPose,
    pub host_pose:Option<transport::BodyPose>,
    /// Stable actual catalogue ID, for presentation-only localization. An
    /// unknown/missing translation must not change the body/equipment proof.
    pub tool_id:&'a str,
    pub tool_name:&'a str,
    pub shared_balance:f64,
    pub shared_area_m2:f64,
    pub paused:bool,
    pub controls_ready:bool,
}
impl SplitPartnerView<'_>{
    fn valid(&self)->bool{
        !self.tool_name.is_empty()&&self.tool_name.len()<=256&&!self.tool_name.chars().any(char::is_control)
            &&self.shared_balance.is_finite()&&self.shared_balance>=0.
            &&self.shared_area_m2.is_finite()&&self.shared_area_m2>=0.
    }
}
#[derive(Clone)]
struct PrimarySnapshot{
    entity:Entity,original_viewport:Option<Viewport>,applied_viewport:Viewport,
    original_layers:Option<RenderLayers>,
}
struct PrimaryRead{
    entity:Entity,window:Entity,size:UVec2,scale_factor:f32,perspective:PerspectiveProjection,
    order:isize,viewport:Option<Viewport>,layers:Option<RenderLayers>,
    clear:ClearColorConfig,hdr:bool,msaa:Option<Msaa>,tone:Option<Tonemapping>,
    exposure:Option<Exposure>,grading:Option<ColorGrading>,fog:Option<DistanceFog>,sky:Option<Skybox>,bloom:Option<Bloom>,
}
fn targets_window(target:&RenderTarget,window:Entity)->bool{
    matches!(target,RenderTarget::Window(WindowRef::Primary))
        ||matches!(target,RenderTarget::Window(WindowRef::Entity(entity)) if *entity==window)
}
impl PrimaryRead{
    fn actual(world:&mut World)->Result<Self,String>{
        let (window,size,scale_factor)={
            let mut query=world.query_filtered::<(Entity,&Window),With<PrimaryWindow>>();
            let (entity,window)=query.single(world).map_err(|_|"local split requires exactly one PrimaryWindow")?;
            if !window.width().is_finite()||!window.height().is_finite()||window.width()<640.||window.height()<480.{
                return Err("local split needs at least 640x480 logical screen pixels".into());
            }
            (entity,UVec2::new(window.physical_width(),window.physical_height()),window.scale_factor())
        };
        let (entity,perspective,order,viewport,layers,clear)={
            let mut query=world.query_filtered::<(Entity,&Camera,&Projection,&RenderTarget,Option<&RenderLayers>,Has<Camera3d>),With<GlobalCamera>>();
            let (entity,camera,projection,target,layers,is_3d)=query.single(world).map_err(|_|"local split requires one actual GlobalCamera")?;
            let Projection::Perspective(lens)=projection else{return Err("local split requires actual perspective camera".into());};
            if !is_3d||!camera.is_active||!targets_window(target,window)||camera.sub_camera_view.is_some()
                ||layers.is_some_and(|l|!l.intersects(&RenderLayers::layer(0))){
                return Err("local split cannot expose an inactive/menu/foreign primary camera".into());
            }
            (entity,lens.clone(),camera.order,camera.viewport.clone(),layers.cloned(),camera.clear_color.clone())
        };
        let mut query=world.query_filtered::<(Entity,&Camera,&RenderTarget),With<Camera3d>>();
        if query.iter(world).any(|(other,c,t)|other!=entity&&c.is_active&&targets_window(t,window)
            &&world.get::<SplitPartnerCamera>(other).is_none()){
            return Err("local split already has an unrelated active window camera".into());
        }
        Ok(Self{entity,window,size,scale_factor,perspective,order,viewport,layers,clear,
            hdr:world.get::<Hdr>(entity).is_some(),msaa:world.get::<Msaa>(entity).copied(),
            tone:world.get::<Tonemapping>(entity).copied(),exposure:world.get::<Exposure>(entity).cloned(),
            grading:world.get::<ColorGrading>(entity).cloned(),fog:world.get::<DistanceFog>(entity).cloned(),
            sky:world.get::<Skybox>(entity).cloned(),bloom:world.get::<Bloom>(entity).cloned()})
    }
}
fn split_viewports(size:UVec2)->Option<(Viewport,Viewport)>{
    if size.x<640||size.y<480{return None;}
    let top=size.y/2;
    Some((Viewport{physical_position:UVec2::ZERO,physical_size:UVec2::new(size.x,top),..default()},
        Viewport{physical_position:UVec2::new(0,top),physical_size:UVec2::new(size.x,size.y-top),..default()}))
}
fn same_viewport(a:Option<&Viewport>,b:Option<&Viewport>)->bool{
    match(a,b){
        (None,None)=>true,
        (Some(a),Some(b))=>a.physical_position==b.physical_position&&a.physical_size==b.physical_size&&a.depth==b.depth,
        _=>false,
    }
}
/// The camera owns its own logical viewport aspect ratio. For odd-height
/// splits the two ratios are genuinely different. Use the same dimensions
/// and division as Bevy's camera_system/PerspectiveProjection::update, so
/// copying the upper camera never undoes the lower camera's correct ratio.
fn partner_perspective(mut lens:PerspectiveProjection,viewport:&Viewport,scale_factor:f32)->PerspectiveProjection{
    if scale_factor.is_finite()&&scale_factor>0.{
        let logical=viewport.physical_size.as_vec2()/scale_factor;
        let ratio=logical.x/logical.y;
        if logical.is_finite()&&logical.min_element()>0.&&ratio.is_finite()&&ratio>0.{
            lens.aspect_ratio=ratio;
        }
    }
    lens
}
fn same_float(a:f32,b:f32)->bool{a.to_bits()==b.to_bits()}
fn same_projection(a:&Projection,b:&Projection)->bool{
    match(a,b){
        (Projection::Perspective(a),Projection::Perspective(b))=>
            same_float(a.fov,b.fov)&&same_float(a.aspect_ratio,b.aspect_ratio)
                &&same_float(a.near,b.near)&&same_float(a.far,b.far)
                &&a.near_clip_plane.to_array().map(f32::to_bits)==b.near_clip_plane.to_array().map(f32::to_bits),
        _=>false,
    }
}
fn same_clear(a:&ClearColorConfig,b:&ClearColorConfig)->bool{
    match(a,b){
        (ClearColorConfig::Default,ClearColorConfig::Default)|(ClearColorConfig::None,ClearColorConfig::None)=>true,
        (ClearColorConfig::Custom(a),ClearColorConfig::Custom(b))=>a==b,
        _=>false,
    }
}
fn same_distance_fog(a:&DistanceFog,b:&DistanceFog)->bool{
    a.color==b.color&&a.directional_light_color==b.directional_light_color
        &&same_float(a.directional_light_exponent,b.directional_light_exponent)
        &&match(&a.falloff,&b.falloff){
            (FogFalloff::Linear{start:a,end:b},FogFalloff::Linear{start:c,end:d})=>same_float(*a,*c)&&same_float(*b,*d),
            (FogFalloff::Exponential{density:a},FogFalloff::Exponential{density:b})
                |(FogFalloff::ExponentialSquared{density:a},FogFalloff::ExponentialSquared{density:b})=>same_float(*a,*b),
            (FogFalloff::Atmospheric{extinction:a,inscattering:b},FogFalloff::Atmospheric{extinction:c,inscattering:d})=>
                a.to_array().map(f32::to_bits)==c.to_array().map(f32::to_bits)
                    &&b.to_array().map(f32::to_bits)==d.to_array().map(f32::to_bits),
            _=>false,
        }
}
fn same_bloom(a:&Bloom,b:&Bloom)->bool{
    same_float(a.intensity,b.intensity)&&same_float(a.low_frequency_boost,b.low_frequency_boost)
        &&same_float(a.low_frequency_boost_curvature,b.low_frequency_boost_curvature)&&same_float(a.high_pass_frequency,b.high_pass_frequency)
        &&same_float(a.prefilter.threshold,b.prefilter.threshold)&&same_float(a.prefilter.threshold_softness,b.prefilter.threshold_softness)
        &&a.composite_mode==b.composite_mode&&a.max_mip_dimension==b.max_mip_dimension
        &&a.scale.to_array().map(f32::to_bits)==b.scale.to_array().map(f32::to_bits)
}
fn same_skybox(a:&Skybox,b:&Skybox)->bool{
    a.image==b.image&&same_float(a.brightness,b.brightness)
        &&a.rotation.to_array().map(f32::to_bits)==b.rotation.to_array().map(f32::to_bits)
}
/// Read actual components, not last-written values. This avoids marking
/// stable view state Changed while still repairing externally altered or
/// missing components on the same validated P2 camera.
fn mirror<T:Component>(entity:&mut EntityWorldMut<'_>,value:T,equal:impl FnOnce(&T,&T)->bool){
    if entity.get::<T>().is_none_or(|current|!equal(current,&value)){entity.insert(value);}
}
fn mirror_optional<T:Component>(entity:&mut EntityWorldMut<'_>,value:Option<T>,equal:impl FnOnce(&T,&T)->bool){
    if let Some(value)=value{mirror(entity,value,equal);}
    else if entity.contains::<T>(){entity.remove::<T>();}
}
fn sync_partner_camera(entity:&mut EntityWorldMut<'_>,primary:PrimaryRead,order:isize,bottom:Viewport,
    transform:Transform,partner_layers:RenderLayers,controls_ready:bool)->Result<(),String>{
    let lens=partner_perspective(primary.perspective,&bottom,primary.scale_factor);
    mirror(entity,transform,|a,b|a==b);
    mirror(entity,GlobalTransform::from(transform),|a,b|a==b);
    mirror(entity,Projection::Perspective(lens),same_projection);
    mirror(entity,partner_layers,|a,b|a==b);
    if let Some(mut camera)=entity.get_mut::<Camera>(){
        if camera.order!=order{camera.order=order;}
        if !same_viewport(camera.viewport.as_ref(),Some(&bottom)){camera.viewport=Some(bottom);}
        if !camera.is_active{camera.is_active=true;}
        if !same_clear(&camera.clear_color,&primary.clear){camera.clear_color=primary.clear;}
    }else{return Err("local partner Camera component missing".into());}
    if primary.hdr&&!entity.contains::<Hdr>(){entity.insert(Hdr);}
    else if !primary.hdr&&entity.contains::<Hdr>(){entity.remove::<Hdr>();}
    mirror_optional(entity,primary.msaa,|a,b|a==b);
    mirror_optional(entity,primary.tone,|a,b|a==b);
    // Preserve the established optional Exposure/ColorGrading fallback:
    // the owner supplies a value when present; absence did not remove P2's.
    if let Some(value)=primary.exposure{mirror(entity,value,|a,b|same_float(a.ev100,b.ev100));}
    if let Some(value)=primary.grading{mirror(entity,value,|a,b|a==b);}
    mirror_optional(entity,primary.fog,same_distance_fog);
    mirror_optional(entity,primary.bloom.filter(|_|primary.hdr&&controls_ready),same_bloom);
    // Same actual cubemap handle; no other sky generator or lighting authority.
    mirror_optional(entity,primary.sky.filter(|_|controls_ready),same_skybox);
    Ok(())
}
pub(super) fn primary_hud_size(window:&Window,primary:&Camera)->Vec2{
    let normal=Vec2::new(window.width(),window.height());let scale=window.scale_factor();
    if !scale.is_finite()||scale<=0.{return normal;}
    primary.viewport.as_ref().map_or(normal,|v|v.physical_size.as_vec2()/scale)
}
fn valid_unit(v:DVec3)->bool{v.is_finite()&&(v.length_squared()-1.).abs()<=1e-6}
fn camera_transform(frame:LocalFrame,body:transport::BodyPose)->Result<Transform,String>{
    let foot=DVec3::from_array(body.foot_body);let eye=DVec3::from_array(body.camera_origin);
    let forward=DVec3::from_array(body.camera_forward);let up=DVec3::from_array(body.camera_up);
    let right=DVec3::from_array(body.camera_right);let heading=DVec3::from_array(body.heading);
    let delta=eye-foot;
    if !foot.is_finite()||foot.length_squared()<=1.||!eye.is_finite()
        ||![forward,up,right,heading].into_iter().all(valid_unit)
        ||delta.length()>10.||delta.dot(up)<=0.||(delta-up*delta.dot(up)).length()>1e-5
        ||(foot.normalize()-up).length()>1e-6||heading.dot(up).abs()>1e-6
        ||right.dot(up).abs()>1e-6||forward.dot(right).abs()>1e-6
        ||(heading.cross(up)-right).length()>1e-6||forward.dot(heading)<0.
        ||forward.cross(up).length_squared()<1e-6{
        return Err("local split partner camera needs the actual valid accepted body pose".into());
    }
    let pos=frame.body_to_local(eye).as_vec3();
    let f=frame.vector_to_local(forward).as_vec3();let u=frame.vector_to_local(up).as_vec3();
    if !pos.is_finite()||!f.is_finite()||!u.is_finite(){return Err("local split rebase is invalid".into());}
    Ok(Transform::from_translation(pos).looking_to(f,u))
}
fn pad_hint(settings:&ControlSettings,lang:Language,action:A)->String{
    if lang==Language::En{settings.label_en(action,BindingDevice::Gamepad)}
    else{settings.label(action,BindingDevice::Gamepad)}
}
/// The shop accepts MenuUp/MenuDown and the ordinary previous/next tool
/// bindings. Prefer the latter only if their single physical button really
/// cycles in this context. MenuActivate/Back and opposite MenuUp/Down
/// override foot bindings; membership/pause/shop toggles also take priority
/// unless the desired menu direction owns that same button. No second input
/// reader is involved: these are only labels of existing semantic actions.
fn shop_cycle_action(settings:&ControlSettings,previous:bool)->A{
    let (foot,menu,opposite)=if previous{(A::PreviousTool,A::MenuUp,A::MenuDown)}
        else{(A::NextTool,A::MenuDown,A::MenuUp)};
    if let Some(button)=settings.pad_button(foot){
        let matches=|action|settings.pad_button(action)==Some(button);
        if !matches(A::MenuActivate)&&!matches(A::MenuBack)&&!matches(opposite)
            &&(matches(menu)||![A::SplitJoinLeave,A::Pause,A::OpenShop].into_iter().any(matches)){
            return foot;
        }
    }
    menu
}
fn shop_hints(settings:&ControlSettings,lang:Language)->String{
    let previous=pad_hint(settings,lang,shop_cycle_action(settings,true));
    let next=pad_hint(settings,lang,shop_cycle_action(settings,false));
    let activate=pad_hint(settings,lang,A::MenuActivate);
    let back=pad_hint(settings,lang,A::MenuBack);
    format!("{previous}: {} · {next}: {} · {activate}: {} · {back}: {}",
        lang.text("zurück","prev"),lang.text("weiter","next"),
        lang.text("wählen/bestätigen","select/confirm"),lang.text("schließen","close"))
}
fn foot_hints(settings:&ControlSettings,lang:Language,paused:bool,ready:bool,shared_locked:bool)->String{
    if shared_locked{return lang.text("Eingabe gesperrt","Controls locked").into();}
    let pause=pad_hint(settings,lang,A::Pause);
    let leave=pad_hint(settings,lang,A::SplitJoinLeave);
    // This viewport exists only for an already bound partner. The same
    // membership action leaves here; joining uses the existing owner path.
    let mut hints=format!("{pause}: {} · {leave}: {}",
        if paused{lang.text("Fortsetzen","Resume")}else{lang.text("Pause","Pause")},
        lang.text("verlassen","leave"));
    // The existing split dispatcher only opens the personal shop from a
    // current, unpaused actor. Do not promise that edge while it is blocked.
    if ready&&!paused{
        let shop=pad_hint(settings,lang,A::OpenShop);
        hints.push_str(&format!(" · {shop}: {}",lang.text("Werkzeuge","tools")));
    }
    hints
}
fn partner_quote_label(row:&native_split_input::SplitPartnerShopRead,settings:&ControlSettings,lang:Language,can_act:bool)->String{
    if !row.price_euros.is_finite()||row.price_euros<0.{
        return lang.text("Kein gültiges Angebot","No valid offer").into();
    }
    let activate=pad_hint(settings,lang,A::MenuActivate);
    let status=if !can_act{lang.text("Eingabe gesperrt","Controls locked").into()}
        else if row.owned{format!("{} · {activate}: {}",lang.text("Im Besitz","Owned"),lang.text("ausrüsten","equip"))}
        else if !row.can_purchase{lang.text("Kauf nicht bereit","Purchase unavailable").into()}
        else if row.confirm_purchase{format!("{activate} {}: {}",lang.text("erneut","again"),lang.text("Kauf bestätigen","confirm purchase"))}
        else{format!("{activate}: {}",lang.text("Kauf vorbereiten","prepare purchase"))};
    let name=lang.equipment_name(&row.tool_id,&row.tool_name);
    format!("{name} · {} € · {status}",lang.plain_decimal(row.price_euros,2))
}
struct SplitHud{root:Entity,label:Entity,metrics:Entity,status:Entity,reticle:Entity}
impl SplitHud{
    fn spawn(world:&mut World,camera:Entity)->Result<Self,String>{
        let assets=world.get_resource::<AssetServer>().ok_or("local split HUD asset server unavailable")?;
        let regular:Handle<Font>=assets.load(brand::FONT_BODY);
        let bold:Handle<Font>=assets.load(brand::FONT_HEAD);
        let mono:Handle<Font>=assets.load(brand::FONT_METRIC);
        let reticle_image:Handle<Image>=assets.load("ui/alw/hud/reticle.png");
        let material=brand::material(brand::SurfaceKind::Card,brand::Tone::Secondary,brand::State::Normal);
        let panel_image=material.image(assets.load(material.path));
        let root=world.spawn((Name::new("E292 P2 confirmed HUD"),UiTargetCamera(camera),Pickable::IGNORE,
            Node{position_type:PositionType::Absolute,width:percent(100.),height:percent(100.),..default()})).id();
        // A P2 camera owns its own logical viewport. Keep identity/tool and
        // confirmed shared economy in opposite small corners; long input or
        // shop instructions belong at the lower edge rather than a tall
        // top-left sheet expanding through the actual play area. Same
        // passive labels, shared material, active camera and authority.
        let corner=|left:bool|Node{
            position_type:PositionType::Absolute,top:px(14.),
            left:if left{px(14.)}else{Val::Auto},right:if left{Val::Auto}else{px(14.)},
            width:percent(43.),max_width:px(300.),flex_direction:FlexDirection::Column,
            padding:UiRect::axes(px(12.),px(7.)),border_radius:BorderRadius::all(px(brand::RADIUS)),
            ..default()
        };
        let identity=world.spawn((ChildOf(root),Pickable::IGNORE,Name::new("P2 actual identity and selected tool"),
            corner(true),BackgroundColor(material.fallback),panel_image.clone())).id();
        let statistics=world.spawn((ChildOf(root),Pickable::IGNORE,Name::new("P2 confirmed team funds and progress"),
            corner(false),BackgroundColor(material.fallback),panel_image.clone())).id();
        let status_panel=world.spawn((ChildOf(root),Pickable::IGNORE,Name::new("P2 actual state / control guidance"),
            Node{position_type:PositionType::Absolute,left:px(14.),bottom:px(14.),width:percent(83.),max_width:px(660.),
                flex_direction:FlexDirection::Column,padding:UiRect::axes(px(12.),px(7.)),
                border_radius:BorderRadius::all(px(brand::RADIUS)),..default()},
            BackgroundColor(material.fallback),panel_image)).id();
        let label=world.spawn((ChildOf(identity),Pickable::IGNORE,Text::new(""),
            TextFont{font:bold.into(),..TextFont::from_font_size(17.)},TextColor(brand::CREAM))).id();
        let metrics=world.spawn((ChildOf(statistics),Pickable::IGNORE,Text::new(""),
            TextFont{font:mono.into(),..TextFont::from_font_size(14.)},TextColor(brand::CREAM))).id();
        let status=world.spawn((ChildOf(status_panel),Pickable::IGNORE,Text::new(""),
            TextFont{font:regular.into(),..TextFont::from_font_size(14.)},TextColor(brand::CREAM))).id();
        let reticle=world.spawn((ChildOf(root),Pickable::IGNORE,ImageNode::new(reticle_image),
            Node{position_type:PositionType::Absolute,left:percent(50.),top:percent(50.),width:px(23.),height:px(23.),
                margin:UiRect{left:px(-11.5),top:px(-11.5),..default()},..default()},Visibility::Hidden)).id();
        world.spawn((ChildOf(root),Pickable::IGNORE,
            Node{position_type:PositionType::Absolute,top:px(0.),left:px(0.),width:percent(100.),height:px(2.),..default()},
            BackgroundColor(brand::EDGE)));
        Ok(Self{root,label,metrics,status,reticle})
    }
    fn update(&self,world:&mut World,view:&SplitPartnerView<'_>)->Result<(),String>{
        if world.get_entity(self.root).is_err(){return Err("local partner HUD no longer exists".into());}
        let lang=native_language::selected(world);
        let settings=native_split_input::split_controls_read(world);
        let (focused,shared_modal)=native_split_input::split_shared_input_gate(world,&settings);
        let shared_locked=!focused||shared_modal;
        let input=world.get_resource::<native_split_input::NativeSplitInput>();
        let shop_open=input.is_some_and(|input|input.partner_shop_open());
        let title=format!("{} · {}",lang.text("Spieler 2","Player 2"),lang.equipment_name(view.tool_id,view.tool_name));
        let activity=if view.paused{lang.text("Pausiert","Paused")}else if view.controls_ready&&!shared_locked{lang.text("Bereit","Ready")}
            else{lang.text("Eingabe gesperrt","Controls locked")};
        let metrics=format!("{} {}\n{} {} m²",
            lang.text("Teamkasse","Shared funds"),lang.plain_decimal(view.shared_balance,2),
            lang.text("Aufgetaut","Thawed"),lang.plain_decimal(view.shared_area_m2,2));
        let near=lang.text("Lokaler Koop · zu Fuß","Local co-op · on foot");
        let text=if shop_open{
            let can_act=view.controls_ready&&!view.paused&&!shared_locked;
            let quote=input.and_then(|i|i.partner_shop_read()).map_or_else(
                ||lang.text("Werkzeugangebot wird bestätigt …","Awaiting confirmed tool offer …").to_owned(),
                |row|partner_quote_label(row,&settings,lang,can_act));
            let hints=if can_act{shop_hints(&settings,lang)}
                else{lang.text("Eingabe gesperrt","Controls locked").into()};
            format!("{}\n{}\n{}",quote,hints,near)
        }else{
            let hints=foot_hints(&settings,lang,view.paused,view.controls_ready,shared_locked);
            // Do not falsely announce "Ready" or duplicate the shared lock;
            // keep the independently meaningful own pause state if paused.
            if shared_locked&&!view.paused{format!("{hints}\n{near}")}
            else{format!("{activity} · {hints}\n{near}")}
        };
        for (entity,next) in [(self.label,title),(self.metrics,metrics),(self.status,text)]{
            let mut label=world.get_mut::<Text>(entity).ok_or("local partner HUD text unavailable")?;
            if label.0!=next{label.0=next;}
        }
        let visible=if view.controls_ready&&!view.paused&&!shop_open&&!shared_locked{Visibility::Inherited}else{Visibility::Hidden};
        world.get_mut::<Visibility>(self.reticle).ok_or("local partner reticle unavailable")?.set_if_neq(visible);
        Ok(())
    }
}
#[derive(Clone)]
struct LayerWrite{previous:Option<RenderLayers>,written:RenderLayers}
fn restore_layer(world:&mut World,entity:Entity,write:LayerWrite){
    // Leave another system's subsequent change untouched (notably menu none).
    if world.get::<RenderLayers>(entity)!=Some(&write.written){return;}
    if let Ok(mut e)=world.get_entity_mut(entity){
        if let Some(previous)=write.previous{e.insert(previous);}else{e.remove::<RenderLayers>();}
    }
}
/// The actual installed exclusive road may outlive a temporarily waiting
/// or cleared P2 camera. Keep the primary mesh illuminated and visible in
/// the ordinary primary world view until that exact road is replaced.
fn actual_road_layer(world:&World,layer:usize)->bool{
    let Some(roads)=world.get_resource::<NativeDecorRoad>()else{return false;};
    let row=if layer==PRIMARY_ROAD_LAYER{roads.joined.as_ref()}else if layer==PARTNER_ROAD_LAYER{roads.peer_joined.as_ref()}else{return false;};
    row.is_some_and(|(entity,mesh,_)|
        world.get::<RenderLayers>(*entity)==Some(&RenderLayers::layer(layer))
        &&world.get::<Mesh3d>(*entity).is_some_and(|m|m.0==*mesh)
        &&world.get::<Visibility>(*entity)==Some(&Visibility::Inherited)
        &&world.get_resource::<Assets<Mesh>>().is_some_and(|a|a.get(mesh).is_some()))
}
fn strip_split(layers:RenderLayers)->RenderLayers{
    SPLIT_LAYERS.into_iter().fold(layers,|value,layer|value.without(layer))
}
fn layer_tree(world:&World,root:Entity,layer:usize,desired:&mut BTreeMap<Entity,RenderLayers>)->Result<(),String>{
    let mut pending=vec![root];let mut visited=BTreeSet::new();
    while let Some(entity)=pending.pop(){
        if !visited.insert(entity){continue;}
        if visited.len()>MAX_LAYER_NODES{return Err("local split original avatar/viewmodel tree exceeds bounded presentation".into());}
        if world.get_entity(entity).is_err(){continue;}
        if entity==root||world.get::<Mesh3d>(entity).is_some(){desired.insert(entity,RenderLayers::layer(layer));}
        if let Some(children)=world.get::<Children>(entity){pending.extend(children.iter());}
    }
    Ok(())
}
fn exact_body_root(world:&World,root:Entity,frame:LocalFrame,pose:transport::BodyPose)->Result<bool,String>{
    if world.get::<Visibility>(root).is_none_or(|v|*v==Visibility::Hidden){return Ok(false);}
    let position=frame.body_to_local(DVec3::from_array(pose.foot_body)).as_vec3();
    let transform=world.get::<Transform>(root).ok_or("ordinary local partner avatar pose unavailable")?;
    if !position.is_finite()||transform.translation.distance(position)>0.35{
        return Err("ordinary avatar root differs from actual local split body".into());
    }
    Ok(true)
}
fn ignore_avatar_contacts(world:&mut World,root:Entity){
    let mut pending=vec![root];let mut nodes=Vec::new();let mut visited=BTreeSet::new();
    while let Some(entity)=pending.pop(){
        if !visited.insert(entity)||visited.len()>MAX_LAYER_NODES{break;}
        if world.get::<Mesh3d>(entity).is_some(){nodes.push(entity);}
        if let Some(children)=world.get::<Children>(entity){pending.extend(children.iter());}
    }
    // A real GLB can publish late descendants or another owner can change a
    // mesh tag. Keep the bounded live traversal but never reinsert Ignore
    // on an unchanged mesh (avoids Changed<ContactTag> in contact readers).
    for entity in nodes{
        if world.get_entity(entity).is_ok()&&world.get::<SceneContactTag>(entity)!=Some(&SceneContactTag::Ignore){
            world.entity_mut(entity).insert(SceneContactTag::Ignore);
        }
    }
}
#[derive(Clone,Copy)]
struct PresentedPair{
    identity:replica::WorldIdentity,binding:transport::SessionBinding,source:u64,
    frame:LocalFrame,body:transport::BodyPose,
}
#[derive(Resource,Default)]
struct SplitState{
    primary:Option<PrimarySnapshot>,partner:Option<Entity>,hud:Option<SplitHud>,presented:Option<PresentedPair>,
    host_avatar:Option<GlobalPlayerAvatar>,partner_avatar:Option<GlobalPlayerAvatar>,
    borrowed_host:Option<Entity>,borrowed_partner:Option<Entity>,
    layers:BTreeMap<Entity,LayerWrite>,
    fallback_road_layers:BTreeMap<Entity,LayerWrite>,
}
impl SplitState{
    fn sync_layers(&mut self,world:&mut World,primary:Entity)->Result<(),String>{
        let mut desired=BTreeMap::new();
        let current=world.get::<RenderLayers>(primary).cloned().unwrap_or_default();
        let primary_road=actual_road_layer(world,PRIMARY_ROAD_LAYER);
        let peer_road=actual_road_layer(world,PARTNER_ROAD_LAYER);
        if current.intersects(&RenderLayers::layer(0)){
            let ordinary=current.without(PARTNER_ROAD_LAYER).without(PRIMARY_ROAD_LAYER).with(PARTNER_BODY_LAYER).with(PRIMARY_EGO_LAYER);
            desired.insert(primary,if primary_road{ordinary.with(PRIMARY_ROAD_LAYER)}else{ordinary});
        }
        // Original P1-only viewmodels remain single-instance.
        let ego_roots={
            let mut query=world.query_filtered::<(Entity,&Name),Without<ChildOf>>();
            query.iter(world).filter(|(_,name)|matches!(name.as_str(),
                "E226 Ego"|"Eigener Schwimmring"|"Eigene Jacke im Ring"|"Eigene rechte Schwimmhand"|"Eigene linke Schwimmhand"))
                .map(|(entity,_)|entity).collect::<Vec<_>>()
        };
        if ego_roots.len()>5{return Err("duplicate original first-person view root".into());}
        for root in ego_roots{layer_tree(world,root,PRIMARY_EGO_LAYER,&mut desired)?;}
        if let Some(root)=self.borrowed_host{layer_tree(world,root,HOST_BODY_LAYER,&mut desired)?;}
        if let Some(root)=self.borrowed_partner{layer_tree(world,root,PARTNER_BODY_LAYER,&mut desired)?;}
        // The same shared actual lights illuminate exclusive avatar layers.
        {
            let mut query=world.query_filtered::<(Entity,Option<&RenderLayers>),Or<(With<DirectionalLight>,With<PointLight>,With<SpotLight>)>>();
            for (entity,layers) in query.iter(world){
                let value=layers.cloned().unwrap_or_default();
                if value.intersects(&RenderLayers::layer(0)){
                    let mut value=value.without(PRIMARY_ROAD_LAYER).without(PARTNER_ROAD_LAYER)
                        .with(HOST_BODY_LAYER).with(PARTNER_BODY_LAYER).with(PRIMARY_EGO_LAYER);
                    if primary_road{value=value.with(PRIMARY_ROAD_LAYER);}
                    if peer_road{value=value.with(PARTNER_ROAD_LAYER);}
                    desired.insert(entity,value);
                }
            }
        }
        let stale=self.layers.keys().filter(|e|!desired.contains_key(e)).copied().collect::<Vec<_>>();
        for entity in stale{if let Some(write)=self.layers.remove(&entity){restore_layer(world,entity,write);}}
        for (entity,written) in desired{
            let current=world.get::<RenderLayers>(entity).cloned();
            if current.as_ref()==Some(&written){continue;}
            if let Some(write)=self.layers.get_mut(&entity){
                if current.as_ref()!=Some(&write.written){write.previous=current;}
                write.written=written.clone();
            }else{
                let previous=if entity==primary{self.primary.as_ref().and_then(|p|p.original_layers.clone())}else{current};
                self.layers.insert(entity,LayerWrite{previous,written:written.clone()});
            }
            if let Ok(mut e)=world.get_entity_mut(entity){e.insert(written);}
        }
        Ok(())
    }
    fn hide_avatars(&mut self,world:&mut World){
        self.borrowed_host=None;self.borrowed_partner=None;
        if let Some(mut avatar)=self.host_avatar.take(){avatar.clear(world);}
        if let Some(mut avatar)=self.partner_avatar.take(){avatar.clear(world);}
    }
    fn sync_avatars(&mut self,world:&mut World,frame:LocalFrame,view:&SplitPartnerView<'_>)->Result<(),String>{
        let existing_remote=native_visuals::remote_player::foot_body(world).flatten();
        let existing_guest=GlobalPlayerAvatar::visible_unlayered_root(world,GUEST_BODY_ASSET).map_err(str::to_owned)?;
        if existing_remote.is_some()&&existing_guest.is_some()&&existing_remote!=existing_guest{
            return Err("duplicate ordinary local partner avatar presentation".into());
        }
        self.borrowed_partner=None;
        if let Some(root)=existing_remote.or(existing_guest){
            if exact_body_root(world,root,frame,view.pose)?{self.borrowed_partner=Some(root);}
        }
        self.borrowed_host=None;
        if let Some(pose)=view.host_pose{
            if let Some(root)=GlobalPlayerAvatar::visible_unlayered_root(world,HOST_BODY_ASSET).map_err(str::to_owned)?{
                if exact_body_root(world,root,frame,pose)?{self.borrowed_host=Some(root);}
            }
        }
        let update=|world:&mut World,slot:&mut Option<GlobalPlayerAvatar>,asset:&'static str,layer:usize,
                    body:Option<transport::BodyPose>,borrowed:Option<Entity>|->Result<(),String>{
            if borrowed.is_some()||body.is_none(){
                if let Some(mut avatar)=slot.take(){avatar.clear(world);}return Ok(());
            }
            let body=body.unwrap();
            let avatar=slot.get_or_insert_with(||GlobalPlayerAvatar::with_view_layer(asset,layer));
            // No authored standing-body crouch rig; do not show false art.
            avatar.sync(world,frame,DVec3::from_array(body.foot_body),DVec3::from_array(body.heading),!body.crouched,false)
                .map_err(str::to_owned)?;
            if let Some(root)=avatar.entity(){ignore_avatar_contacts(world,root);}
            Ok(())
        };
        update(world,&mut self.host_avatar,HOST_BODY_ASSET,HOST_BODY_LAYER,view.host_pose,self.borrowed_host)?;
        update(world,&mut self.partner_avatar,GUEST_BODY_ASSET,PARTNER_BODY_LAYER,Some(view.pose),self.borrowed_partner)?;
        Ok(())
    }
    fn clear_fallback_road_layers(&mut self,world:&mut World){
        for (entity,write) in std::mem::take(&mut self.fallback_road_layers){restore_layer(world,entity,write);}
    }
    fn sync_fallback_road_layers(&mut self,world:&mut World){
        let mut desired=BTreeMap::new();
        if actual_road_layer(world,PRIMARY_ROAD_LAYER){
            // Never make a hidden Fieldbook/menu camera render the world.
            let visible_primary={
                let mut cameras=world.query_filtered::<(Entity,&Camera,Option<&RenderLayers>),With<GlobalCamera>>();
                cameras.single(world).ok().and_then(|(entity,camera,layer)|{
                    let layer=layer.cloned().unwrap_or_default();
                    (camera.is_active&&layer.intersects(&RenderLayers::layer(0))).then_some((entity,layer))
                })
            };
            if let Some((entity,layer))=visible_primary{
                desired.insert(entity,layer.with(PRIMARY_ROAD_LAYER));
                let mut lights=world.query_filtered::<(Entity,Option<&RenderLayers>),Or<(With<DirectionalLight>,With<PointLight>,With<SpotLight>)>>();
                for (e,layer) in lights.iter(world){
                    let layer=layer.cloned().unwrap_or_default();
                    if layer.intersects(&RenderLayers::layer(0)){desired.insert(e,layer.with(PRIMARY_ROAD_LAYER));}
                }
            }
        }
        let stale=self.fallback_road_layers.keys().filter(|e|!desired.contains_key(e)).copied().collect::<Vec<_>>();
        for entity in stale{if let Some(write)=self.fallback_road_layers.remove(&entity){restore_layer(world,entity,write);}}
        for (entity,written) in desired{
            let current=world.get::<RenderLayers>(entity).cloned();
            if current.as_ref()==Some(&written){continue;}
            if let Some(write)=self.fallback_road_layers.get_mut(&entity){
                if current.as_ref()!=Some(&write.written){write.previous=current;}
                write.written=written.clone();
            }else{self.fallback_road_layers.insert(entity,LayerWrite{previous:current,written:written.clone()});}
            if let Ok(mut e)=world.get_entity_mut(entity){e.insert(written);}
        }
    }
    fn clear(&mut self,world:&mut World){
        self.presented=None;
        if let Some(hud)=self.hud.take(){let _=world.despawn(hud.root);}
        if let Some(partner)=self.partner.take(){let _=world.despawn(partner);}
        self.hide_avatars(world);
        for (entity,write) in std::mem::take(&mut self.layers){restore_layer(world,entity,write);}
        if let Some(primary)=self.primary.take(){
            if world.get::<GlobalCamera>(primary.entity).is_some(){
                if let Some(mut camera)=world.get_mut::<Camera>(primary.entity){
                    if same_viewport(camera.viewport.as_ref(),Some(&primary.applied_viewport)){camera.viewport=primary.original_viewport;}
                }
                // Never restore world layer zero over fieldbook RenderLayers::none.
                if let Some(current)=world.get::<RenderLayers>(primary.entity).cloned(){
                    let stripped=strip_split(current.clone());
                    if current!=stripped{
                        let mut entity=world.entity_mut(primary.entity);
                        if primary.original_layers.is_none()&&stripped==RenderLayers::default(){entity.remove::<RenderLayers>();}
                        else{entity.insert(stripped);}
                    }
                }
            }
        }
    }
    fn reconcile(&mut self,world:&mut World,view:SplitPartnerView<'_>)->Result<(),String>{
        self.presented=None; // any failed/partial reconcile cannot arm P2
        self.clear_fallback_road_layers(world);
        let primary=PrimaryRead::actual(world)?;
        let (top,bottom)=split_viewports(primary.size).ok_or("local split viewport is too small")?;
        let frame=world.get_resource::<Pilot>().ok_or("local split actual rebase unavailable")?.frame;
        let transform=camera_transform(frame,view.pose)?;
        if !view.valid(){return Err("local split confirmed HUD source invalid".into());}
        let partner_order=primary.order.checked_add(1).ok_or("local split camera order overflow")?;
        // A confirmed pose can outlive a temporarily unavailable matching
        // contact/scene frame. Keep targeted waiting UI, not stale 3D.
        let partner_layers=if view.controls_ready{
            let ordinary=RenderLayers::from_layers(&[0,HOST_BODY_LAYER]);
            if actual_road_layer(world,PARTNER_ROAD_LAYER){ordinary.with(PARTNER_ROAD_LAYER)}else{ordinary}
        }else{RenderLayers::none()};
        if let Some(previous)=&mut self.primary{
            if previous.entity!=primary.entity||!same_viewport(primary.viewport.as_ref(),Some(&previous.applied_viewport)){
                return Err("actual primary camera/viewport changed outside local split ownership".into());
            }
            previous.applied_viewport=top.clone();
        }else{
            if primary.viewport.is_some(){return Err("primary viewport already belongs to another mode".into());}
            let mut existing=world.query_filtered::<Entity,With<SplitPartnerCamera>>();
            if existing.iter(world).next().is_some(){return Err("stale local split camera".into());}
            self.primary=Some(PrimarySnapshot{entity:primary.entity,original_viewport:primary.viewport.clone(),
                applied_viewport:top.clone(),original_layers:primary.layers.clone()});
        }
        let primary_entity=primary.entity;
        {
            let mut camera=world.get_mut::<Camera>(primary_entity).ok_or("actual primary camera vanished")?;
            if !same_viewport(camera.viewport.as_ref(),Some(&top)){camera.viewport=Some(top);}
        }
        let partner=if let Some(entity)=self.partner{
            if world.get::<SplitPartnerCamera>(entity).is_none()||world.get::<GlobalCamera>(entity).is_some(){
                return Err("split partner camera no longer uniquely owned".into());
            }
            entity
        }else{
            let entity=world.spawn((Name::new("E292 Player 2 actual view"),SplitPartnerCamera,Camera3d::default(),
                Camera{order:partner_order,viewport:Some(bottom.clone()),clear_color:primary.clear.clone(),..default()},
                RenderTarget::Window(WindowRef::Entity(primary.window)),partner_layers.clone(),
                Projection::Perspective(primary.perspective.clone()),transform,GlobalTransform::from(transform))).id();
            self.partner=Some(entity);
            // No IsDefaultUiCamera, GlobalCamera or SpatialListener marker.
            self.hud=Some(SplitHud::spawn(world,entity)?);
            entity
        };
        {
            let mut entity=world.entity_mut(partner);
            sync_partner_camera(&mut entity,primary,partner_order,bottom,transform,partner_layers,view.controls_ready)?;
        }
        if view.controls_ready{self.sync_avatars(world,frame,&view)?;}else{self.hide_avatars(world);}
        self.sync_layers(world,primary_entity)?;
        self.hud.as_ref().ok_or("local split HUD missing")?.update(world,&view)?;
        if view.controls_ready{
            self.presented=Some(PresentedPair{identity:view.identity,binding:view.binding,source:view.source,frame,body:view.pose});
        }
        Ok(())
    }
}
/// Authoritative P2 input is permitted only with the same current published
/// visible pair. Never treat a collision-ready but missing camera as a
/// usable input target. This read works while the dispatch owns Pilot/Play.
pub(super) fn ready_for_input(world:&World,p:&NativeSessionPlay)->bool{
    let Some(state)=world.get_resource::<SplitState>()else{return false;};
    let (Some(proof),Some(primary),Some(partner),Some(hud))=(state.presented,state.primary.as_ref(),state.partner,state.hud.as_ref())else{return false;};
    if p.bridge.extended_world_identity()!=Some(proof.identity)||p.bridge.local_partner_binding()!=Some(proof.binding)
        ||p.bridge.source_sequence()!=Some(proof.source)||p.object_scene_frame!=Some(proof.frame)
        ||p.controls.local_partner_observer_pose(&p.bridge)!=Some(proof.body){return false;}
    if !world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|s.is_hidden()){return false;}
    let Some(mut q)=world.try_query_filtered::<(Entity,&Window),With<PrimaryWindow>>()else{return false;};
    let Ok((window,w))=q.single(world)else{return false;};
    if !w.focused||!w.width().is_finite()||!w.height().is_finite()||w.width()<640.||w.height()<480.{return false;}
    let Some((top,bottom))=split_viewports(UVec2::new(w.physical_width(),w.physical_height()))else{return false;};
    let camera_ready=|entity,viewport:&Viewport|{
        world.get::<Camera>(entity).is_some_and(|c|c.is_active&&same_viewport(c.viewport.as_ref(),Some(viewport)))
            &&world.get::<RenderTarget>(entity).is_some_and(|t|targets_window(t,window))
            &&world.get::<RenderLayers>(entity).is_none_or(|l|l.intersects(&RenderLayers::layer(0)))
    };
    world.get::<GlobalCamera>(primary.entity).is_some()&&world.get::<SplitPartnerCamera>(partner).is_some()
        &&same_viewport(Some(&primary.applied_viewport),Some(&top))
        &&camera_ready(primary.entity,&top)&&camera_ready(partner,&bottom)
        &&world.get::<UiTargetCamera>(hud.root).is_some_and(|t|t.0==partner)
        &&world.get::<Text>(hud.label).is_some()&&world.get::<Text>(hud.status).is_some()&&world.get_entity(hud.reticle).is_ok()
        &&world.get::<Transform>(partner).zip(camera_transform(proof.frame,proof.body).ok()).is_some_and(|(actual,expected)|
            actual.translation.distance_squared(expected.translation)<1e-5&&actual.rotation.dot(expected.rotation).abs()>0.99999)
}
pub(super) fn install(app:&mut App){app.init_resource::<SplitState>();}
pub(super) fn sync(world:&mut World,partner:Option<SplitPartnerView<'_>>,active:bool)->Result<(),String>{
    if !active{clear(world);return Ok(());}
    let Some(partner)=partner else{clear(world);return Err("local split partner confirmation unavailable".into());};
    if !world.contains_resource::<SplitState>(){return Err("local split presentation was not installed".into());}
    let result=world.resource_scope(|world,mut state:Mut<SplitState>|state.reconcile(world,partner));
    if result.is_err(){clear(world);}
    result
}
pub(super) fn clear(world:&mut World){
    if world.contains_resource::<SplitState>(){world.resource_scope(|world,mut state:Mut<SplitState>|{state.clear(world);state.sync_fallback_road_layers(world);});}
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn actual_window_split_has_two_disjoint_complete_viewports(){
        for size in [UVec2::new(1920,1080),UVec2::new(1281,721),UVec2::new(3440,1440)]{
            let (a,b)=split_viewports(size).unwrap();
            assert_eq!(a.physical_position,UVec2::ZERO);
            assert_eq!(a.physical_size.x,size.x);assert_eq!(b.physical_size.x,size.x);
            assert_eq!(b.physical_position.y,a.physical_size.y);
            assert_eq!(a.physical_size.y+b.physical_size.y,size.y);
        }
        assert!(split_viewports(UVec2::new(1920,479)).is_none());
    }
    #[test]
    fn partner_pose_uses_same_actual_body_coordinates_across_rebase(){
        let foot=DVec3::new(0.0,2000.0,0.0);let eye=foot+DVec3::Y*1.68;
        let heading=-DVec3::Z;let right=heading.cross(DVec3::Y);
        let body=transport::BodyPose{foot_body:foot.to_array(),heading:heading.to_array(),camera_origin:eye.to_array(),
            camera_forward:heading.to_array(),camera_up:DVec3::Y.to_array(),camera_right:right.to_array(),grounded:true,crouched:false};
        for direction in [DVec3::Y,DVec3::new(0.001,1.0,0.001).normalize()]{
            let frame=LocalFrame::from_radial(direction*2000.,direction).unwrap();
            let tr=camera_transform(frame,body).unwrap();
            assert!(frame.local_to_body(tr.translation.as_dvec3()).distance(eye)<1e-5);
            assert!(frame.local_to_body((tr.translation+*tr.forward()).as_dvec3()).distance(eye+heading)<1e-5);
        }
        let mut malformed=body;malformed.camera_origin=[f64::NAN;3];
        assert!(camera_transform(LocalFrame::from_radial(foot,DVec3::Y).unwrap(),malformed).is_err());
    }
    fn changed<T:Component>(world:&World,entity:Entity)->bool{
        world.entity(entity).get_ref::<T>().unwrap().is_changed()
    }
    fn camera_pair(world:&mut World)->(Entity,Entity,Entity){
        let size=UVec2::new(1921,1081);
        // Odd lower height and a non-integer scale exercise Bevy's actual
        // per-view aspect calculation independently of the upper lens.
        let window=world.spawn((PrimaryWindow,Window{
            resolution:bevy::window::WindowResolution::new(size.x,size.y).with_scale_factor_override(1.25),..default()
        })).id();
        let (top,_)=split_viewports(size).unwrap();
        let primary=world.spawn((GlobalCamera,Camera3d::default(),Camera{
            viewport:Some(top),..default()
        },RenderTarget::Window(WindowRef::Entity(window)),Projection::Perspective(PerspectiveProjection::default()),
            Msaa::Sample4,Tonemapping::TonyMcMapface,Hdr,Exposure::SUNLIGHT,ColorGrading::default(),
            DistanceFog::default(),Bloom::NATURAL,Skybox::default())).id();
        let partner=world.spawn((SplitPartnerCamera,Camera3d::default(),
            RenderTarget::Window(WindowRef::Entity(window)))).id();
        (window,primary,partner)
    }
    fn mirror_fixture(world:&mut World,partner:Entity,ready:bool,tr:Transform){
        let primary=PrimaryRead::actual(world).unwrap();
        let (_,bottom)=split_viewports(primary.size).unwrap();
        let layers=if ready{RenderLayers::from_layers(&[0,HOST_BODY_LAYER])}else{RenderLayers::none()};
        let order=primary.order+1;
        sync_partner_camera(&mut world.entity_mut(partner),primary,order,bottom,tr,layers,ready).unwrap();
    }
    #[test]
    fn unchanged_partner_components_are_not_dirty_and_real_changes_are_mirrored(){
        let mut world=World::new();
        let (_,primary,partner)=camera_pair(&mut world);
        let tr=Transform::from_xyz(3.,4.,5.);
        mirror_fixture(&mut world,partner,true,tr);
        let (_,bottom)=split_viewports(UVec2::new(1921,1081)).unwrap();
        let logical=bottom.physical_size.as_vec2()/1.25;
        assert!(matches!(world.get::<Projection>(partner),Some(Projection::Perspective(p)) if same_float(p.aspect_ratio,logical.x/logical.y)));
        world.clear_trackers();
        mirror_fixture(&mut world,partner,true,tr);
        assert!(!changed::<Camera>(&world,partner));
        assert!(!changed::<Projection>(&world,partner));
        assert!(!changed::<Transform>(&world,partner));
        assert!(!changed::<GlobalTransform>(&world,partner));
        assert!(!changed::<RenderLayers>(&world,partner));
        assert!(!changed::<Hdr>(&world,partner));
        assert!(!changed::<Msaa>(&world,partner));
        assert!(!changed::<Tonemapping>(&world,partner));
        assert!(!changed::<Exposure>(&world,partner));
        assert!(!changed::<ColorGrading>(&world,partner));
        assert!(!changed::<DistanceFog>(&world,partner));
        assert!(!changed::<Bloom>(&world,partner));
        assert!(!changed::<Skybox>(&world,partner));

        world.entity_mut(primary).insert((Msaa::Sample2,Exposure::OVERCAST,
            DistanceFog{falloff:FogFalloff::ExponentialSquared{density:0.02},..Default::default()},
            Skybox{brightness:2.,rotation:Quat::from_rotation_y(0.5),..Default::default()},
            Bloom{prefilter:bevy::post_process::bloom::BloomPrefilter{threshold:1.,threshold_softness:0.5},..Bloom::NATURAL}));
        world.get_mut::<ColorGrading>(primary).unwrap().global.post_saturation=0.8;
        if let Projection::Perspective(lens)=&mut *world.get_mut::<Projection>(primary).unwrap(){
            lens.fov=1.1; lens.near_clip_plane=Vec4::new(0.,0.,-1.,-0.2);
        }else{panic!("actual primary perspective missing");}
        world.get_mut::<Camera>(primary).unwrap().clear_color=ClearColorConfig::Custom(Color::WHITE);
        world.clear_trackers();
        let moved=Transform::from_xyz(6.,4.,5.);
        mirror_fixture(&mut world,partner,true,moved);
        assert!(changed::<Camera>(&world,partner));
        assert!(changed::<Projection>(&world,partner));
        assert!(changed::<Transform>(&world,partner));
        assert!(changed::<GlobalTransform>(&world,partner));
        assert!(changed::<Msaa>(&world,partner));
        assert!(changed::<Exposure>(&world,partner));
        assert!(changed::<ColorGrading>(&world,partner));
        assert!(changed::<DistanceFog>(&world,partner));
        assert!(changed::<Bloom>(&world,partner));
        assert!(changed::<Skybox>(&world,partner));
        assert_eq!(world.get::<Transform>(partner),Some(&moved));
        assert_eq!(world.get::<Msaa>(partner),Some(&Msaa::Sample2));
        assert!(same_bloom(world.get::<Bloom>(primary).unwrap(),world.get::<Bloom>(partner).unwrap()));
        assert!(same_distance_fog(world.get::<DistanceFog>(primary).unwrap(),world.get::<DistanceFog>(partner).unwrap()));
        assert!(same_skybox(world.get::<Skybox>(primary).unwrap(),world.get::<Skybox>(partner).unwrap()));

        // Changes to type or presence on the owned P2 camera are repaired.
        world.entity_mut(partner).insert(Projection::Orthographic(OrthographicProjection::default_3d()));
        world.entity_mut(partner).remove::<DistanceFog>();
        mirror_fixture(&mut world,partner,true,moved);
        assert!(matches!(world.get::<Projection>(partner),Some(Projection::Perspective(_))));
        assert!(world.get::<DistanceFog>(partner).is_some());
        // Waiting mode hides the actual world and its effects. Resuming
        // restores actual current values, including the latest cubemap.
        mirror_fixture(&mut world,partner,false,moved);
        assert_eq!(world.get::<RenderLayers>(partner),Some(&RenderLayers::none()));
        assert!(!world.entity(partner).contains::<Bloom>());
        assert!(!world.entity(partner).contains::<Skybox>());
        mirror_fixture(&mut world,partner,true,moved);
        assert!(world.entity(partner).contains::<Bloom>()&&world.entity(partner).contains::<Skybox>());
        // Removing the actual primary settings mirrors absence where the
        // pre-existing contract removes it; Exposure/Grading retain fallback.
        world.entity_mut(primary).remove::<(Hdr,Msaa,Tonemapping,Exposure,ColorGrading,DistanceFog,Bloom,Skybox)>();
        mirror_fixture(&mut world,partner,true,moved);
        assert!(!world.entity(partner).contains::<Hdr>());
        assert!(!world.entity(partner).contains::<Msaa>());
        assert!(!world.entity(partner).contains::<Tonemapping>());
        assert!(!world.entity(partner).contains::<DistanceFog>());
        assert!(!world.entity(partner).contains::<Bloom>());
        assert!(!world.entity(partner).contains::<Skybox>());
        assert!(world.entity(partner).contains::<Exposure>()&&world.entity(partner).contains::<ColorGrading>());
    }

    #[test]
    fn stationary_waiting_reconcile_keeps_camera_ticks_and_resize_leave_restore(){
        let mut world=World::new();
        let (window,primary,partner)=camera_pair(&mut world);
        let (top,_)=split_viewports(UVec2::new(1921,1081)).unwrap();
        let foot=DVec3::Y*2000.; let heading=-DVec3::Z;
        let frame=LocalFrame::from_radial(foot,DVec3::Y).unwrap();
        world.insert_resource(Pilot{dir:DVec3::Y,heading,pitch:0.,captured:false,frame,distance:0.});
        let root=world.spawn_empty().id();
        let label=world.spawn((ChildOf(root),Text::new(""))).id();
        let metrics=world.spawn((ChildOf(root),Text::new(""))).id();
        let status=world.spawn((ChildOf(root),Text::new(""))).id();
        let reticle=world.spawn((ChildOf(root),Visibility::Hidden)).id();
        let mut state=SplitState{
            primary:Some(PrimarySnapshot{entity:primary,original_viewport:None,applied_viewport:top,original_layers:None}),
            partner:Some(partner),hud:Some(SplitHud{root,label,metrics,status,reticle}),..Default::default()
        };
        let identity=replica::WorldIdentity{epoch:1,profile:2};
        let binding=transport::SessionBinding::new(identity,3,4).unwrap();
        let body=transport::BodyPose{foot_body:foot.to_array(),heading:heading.to_array(),camera_origin:(foot+DVec3::Y*1.68).to_array(),
            camera_forward:heading.to_array(),camera_up:DVec3::Y.to_array(),camera_right:heading.cross(DVec3::Y).to_array(),grounded:true,crouched:false};
        // Fixture uses the waiting HUD without any spawned GLB assets. It
        // exercises the actual reconcile, not paired gameplay acceptance.
        let view=||SplitPartnerView{identity,binding,source:1,pose:body,host_pose:None,tool_id:"atem",tool_name:"Atem",
            shared_balance:0.,shared_area_m2:0.,paused:false,controls_ready:false};
        state.reconcile(&mut world,view()).unwrap();
        world.clear_trackers();
        state.reconcile(&mut world,view()).unwrap();
        assert!(!changed::<Camera>(&world,primary));
        assert!(!changed::<RenderLayers>(&world,primary));
        assert!(!changed::<Camera>(&world,partner));
        assert!(!changed::<Projection>(&world,partner));
        assert!(!changed::<Transform>(&world,partner));
        assert!(!changed::<GlobalTransform>(&world,partner));
        assert!(!changed::<RenderLayers>(&world,partner));
        assert!(state.presented.is_none());

        // Window resizing must still patch both viewports immediately.
        world.get_mut::<Window>(window).unwrap().resolution.set_physical_resolution(1600,900);
        world.clear_trackers();
        state.reconcile(&mut world,view()).unwrap();
        let (top,bottom)=split_viewports(UVec2::new(1600,900)).unwrap();
        assert!(same_viewport(world.get::<Camera>(primary).unwrap().viewport.as_ref(),Some(&top)));
        assert!(same_viewport(world.get::<Camera>(partner).unwrap().viewport.as_ref(),Some(&bottom)));
        assert!(changed::<Camera>(&world,primary)&&changed::<Camera>(&world,partner));
        world.clear_trackers();
        state.reconcile(&mut world,view()).unwrap();
        assert!(!changed::<Camera>(&world,primary)&&!changed::<Camera>(&world,partner));

        // Another owner changing current layers must not be overwritten on
        // leave; its unrelated layer remains, and the original P1 viewport returns.
        let foreign=RenderLayers::from_layers(&[0,29]);
        world.entity_mut(primary).insert(foreign.clone());
        state.clear(&mut world);
        assert!(world.get::<Camera>(primary).unwrap().viewport.is_none());
        assert_eq!(world.get::<RenderLayers>(primary),Some(&foreign));
        assert!(world.get_entity(partner).is_err());
    }

    #[test]
    fn avatar_contact_tags_stay_clean_but_late_or_reclassified_meshes_are_updated(){
        let mut world=World::new();
        let root=world.spawn_empty().id();
        let mesh=world.spawn((ChildOf(root),Mesh3d(Handle::default()),SceneContactTag::SolidBlocker)).id();
        ignore_avatar_contacts(&mut world,root);
        assert_eq!(world.get::<SceneContactTag>(mesh),Some(&SceneContactTag::Ignore));
        world.clear_trackers();
        ignore_avatar_contacts(&mut world,root);
        assert!(!changed::<SceneContactTag>(&world,mesh));
        let late=world.spawn((ChildOf(mesh),Mesh3d(Handle::default()))).id();
        world.clear_trackers();
        ignore_avatar_contacts(&mut world,root);
        assert!(!changed::<SceneContactTag>(&world,mesh));
        assert_eq!(world.get::<SceneContactTag>(late),Some(&SceneContactTag::Ignore));
        assert!(changed::<SceneContactTag>(&world,late));
        world.entity_mut(mesh).insert(SceneContactTag::SolidBlocker);
        world.clear_trackers();
        ignore_avatar_contacts(&mut world,root);
        assert!(changed::<SceneContactTag>(&world,mesh));
        assert_eq!(world.get::<SceneContactTag>(mesh),Some(&SceneContactTag::Ignore));
        assert!(!changed::<SceneContactTag>(&world,late));
    }

    fn rebind(settings:&mut ControlSettings,action:A,button:GamepadButton){
        use control_settings::{ControlCommand,CaptureOutcome};
        let keys=ButtonInput::<KeyCode>::default();
        let mouse=ButtonInput::<MouseButton>::default();
        let mut pad=Gamepad::default();
        settings.apply(ControlCommand::BeginCapture{action,device:BindingDevice::Gamepad}).unwrap();
        settings.observe_capture(&keys,&mouse,Some(&pad),true);
        pad.digital_mut().press(button);
        assert_eq!(settings.observe_capture(&keys,&mouse,Some(&pad),true),CaptureOutcome::Applied);
        pad.digital_mut().release(button);
        pad.digital_mut().clear();
        settings.observe_capture(&keys,&mouse,Some(&pad),true);
        settings.observe_capture(&keys,&mouse,Some(&pad),true);
        assert!(!settings.blocked());
        assert_eq!(settings.pad_button(action),Some(button));
    }
    // Real mapped sampler under isolated neutral-gated ECS input, not a
    // synthetic UI label-to-action table and not a native hardware proof.
    fn physical_frame(settings:&ControlSettings,action:A,shop:bool)->global_pad_input::NativePadFrame{
        let mut world=World::new();
        let entity=world.spawn_empty().id();
        let mut pad=Gamepad::default();
        let mut gate=global_pad_input::NativePadInput::default();
        assert!(gate.sample_split_mapped(Some((entity,&pad)),true,true,false,shop,0.016,settings).is_none());
        pad.digital_mut().press(settings.pad_button(action).unwrap());
        gate.sample_split_mapped(Some((entity,&pad)),true,true,false,shop,0.016,settings).unwrap()
    }
    #[test]
    fn partner_hints_follow_rebound_semantic_edges_and_shadowed_shop_keys(){
        use GamepadButton as B;
        let mut world=World::new();
        let defaults=native_split_input::split_controls_read(&world);
        assert_eq!(pad_hint(&defaults,Language::En,A::OpenJournal),"Unbound");
        assert_eq!(pad_hint(&defaults,Language::De,A::OpenJournal),"Nicht belegt");
        assert_eq!(shop_cycle_action(&defaults,true),A::PreviousTool);
        assert_eq!(shop_cycle_action(&defaults,false),A::NextTool);
        let mut settings=defaults.clone();
        rebind(&mut settings,A::PreviousTool,B::DPadDown); // MenuDown shadows previous tool in shop
        rebind(&mut settings,A::MenuUp,B::DPadLeft);
        rebind(&mut settings,A::NextTool,B::Mode);
        rebind(&mut settings,A::MenuActivate,B::C);
        rebind(&mut settings,A::MenuBack,B::Z);
        rebind(&mut settings,A::SplitJoinLeave,B::C); // allowed menu/foot overlap
        rebind(&mut settings,A::Pause,B::DPadLeft);
        rebind(&mut settings,A::OpenShop,B::North);
        // P2 must still display the assigned gamepad when P1 selects
        // keyboard/mouse. A replaced same-revision settings resource is read
        // again; no revision-only label cache can hide this change.
        settings.apply(control_settings::ControlCommand::SetInputMethod(control_settings::InputMethod::KeyboardMouse)).unwrap();
        let reloaded=ControlSettings::from_toml(&settings.to_toml().unwrap()).unwrap();
        assert_eq!(reloaded.revision(),defaults.revision());
        world.insert_resource(reloaded);
        let actual=native_split_input::split_controls_read(&world);
        assert_eq!(shop_cycle_action(&actual,true),A::MenuUp);
        assert_eq!(shop_cycle_action(&actual,false),A::NextTool);
        let menu=shop_hints(&actual,Language::En);
        assert!(menu.contains("D-pad left: prev")&&menu.contains("Mode: next"));
        assert!(menu.contains("C: select/confirm")&&menu.contains("Z: close"));
        assert_ne!(menu,shop_hints(&defaults,Language::En));
        assert!(physical_frame(&actual,shop_cycle_action(&actual,true),true).previous_tool);
        assert!(physical_frame(&actual,shop_cycle_action(&actual,false),true).next_tool);
        assert!(physical_frame(&actual,A::MenuActivate,true).menu_activate);
        assert!(physical_frame(&actual,A::MenuBack,true).menu_back);
        assert!(physical_frame(&actual,A::Pause,false).pause);
        assert!(physical_frame(&actual,A::SplitJoinLeave,false).split_join_leave);
        assert!(physical_frame(&actual,A::OpenShop,false).open_shop);
        // The rejected display alternative is indeed the opposite action.
        let shadowed=physical_frame(&actual,A::PreviousTool,true);
        assert!(shadowed.next_tool&&!shadowed.previous_tool);
        let foot=foot_hints(&actual,Language::En,false,true,false);
        assert!(foot.contains("D-pad left: Pause")&&foot.contains("C: leave")&&foot.contains("Y / Triangle: tools"));
        assert!(!foot_hints(&actual,Language::En,true,true,false).contains(": tools"));
        assert!(foot_hints(&actual,Language::En,true,true,false).contains(": Resume"));
        assert!(!foot_hints(&actual,Language::En,false,false,false).contains(": tools"));
    }

    #[test]
    fn split_hud_distinguishes_shared_input_lock_from_own_pause_and_waiting_scene(){
        use control_settings::ControlCommand;
        let mut world=World::new();
        let window=world.spawn((PrimaryWindow,Window{focused:true,..default()})).id();
        let mut field=cozy_menu::FieldState::default();field.hide_for_gameplay();
        world.insert_resource(field);
        world.insert_resource(cozy_menu::ForestBookLanguage(Language::En));
        world.insert_resource(ControlSettings::default());
        world.insert_resource(NativeControlGate::default());
        world.insert_resource(cozy_menu::loading::LoadingScreen::default());
        let root=world.spawn_empty().id();
        let label=world.spawn((ChildOf(root),Text::new(""))).id();
        let metrics=world.spawn((ChildOf(root),Text::new(""))).id();
        let status=world.spawn((ChildOf(root),Text::new(""))).id();
        let reticle=world.spawn((ChildOf(root),Visibility::Hidden)).id();
        let hud=SplitHud{root,label,metrics,status,reticle};
        let identity=replica::WorldIdentity{epoch:1,profile:2};
        let binding=transport::SessionBinding::new(identity,3,4).unwrap();
        let foot=DVec3::Y*2000.; let heading=-DVec3::Z;
        let body=transport::BodyPose{foot_body:foot.to_array(),heading:heading.to_array(),camera_origin:(foot+DVec3::Y*1.68).to_array(),
            camera_forward:heading.to_array(),camera_up:DVec3::Y.to_array(),camera_right:heading.cross(DVec3::Y).to_array(),grounded:true,crouched:false};
        let mut view=SplitPartnerView{identity,binding,source:1,pose:body,host_pose:None,tool_id:"atem",tool_name:"Atem",
            shared_balance:12.5,shared_area_m2:3.25,paused:false,controls_ready:true};
        let unlocked=|world:&World,ready:bool,paused:bool|{
            let text=&world.get::<Text>(status).unwrap().0;
            assert!(text.contains(if paused{": Resume"}else{": Pause"}));
            assert!(text.contains(": leave"));
            assert_eq!(text.contains(": tools"),ready&&!paused);
            assert_eq!(world.get::<Visibility>(reticle),Some(&if ready&&!paused{Visibility::Inherited}else{Visibility::Hidden}));
        };
        let locked=|world:&World|{
            let text=&world.get::<Text>(status).unwrap().0;
            assert!(text.contains("Controls locked"));
            assert!(!text.contains("Ready")&&!text.contains(": tools")&&!text.contains(": Pause")&&!text.contains(": Resume")&&!text.contains(": leave"));
            assert_eq!(world.get::<Visibility>(reticle),Some(&Visibility::Hidden));
        };
        hud.update(&mut world,&view).unwrap();
        unlocked(&world,true,false);
        view.controls_ready=false;hud.update(&mut world,&view).unwrap();unlocked(&world,false,false);
        view.paused=true;hud.update(&mut world,&view).unwrap();unlocked(&world,false,true);
        view.controls_ready=true;hud.update(&mut world,&view).unwrap();unlocked(&world,true,true);
        // Actual shared fieldbook visibility, not an arbitrary picture state.
        world.resource_mut::<cozy_menu::FieldState>().present(cozy_menu::Page::Pause,"");
        hud.update(&mut world,&view).unwrap();locked(&world);
        world.resource_mut::<cozy_menu::FieldState>().hide_for_gameplay();
        hud.update(&mut world,&view).unwrap();unlocked(&world,true,true);
        // Focus loss suppresses even membership / pause, just as sampler.
        world.get_mut::<Window>(window).unwrap().focused=false;
        hud.update(&mut world,&view).unwrap();locked(&world);
        world.get_mut::<Window>(window).unwrap().focused=true;
        view.paused=false;
        world.resource_mut::<NativeControlGate>().invalidate();
        hud.update(&mut world,&view).unwrap();locked(&world);
        world.insert_resource(NativeControlGate::default());
        let mut settings=world.resource_mut::<ControlSettings>();
        settings.apply(ControlCommand::BeginCapture{action:A::Jump,device:BindingDevice::Gamepad}).unwrap();
        drop(settings);
        hud.update(&mut world,&view).unwrap();locked(&world);
        let mut settings=world.resource_mut::<ControlSettings>();
        settings.apply(ControlCommand::CancelCapture).unwrap();
        let keys=ButtonInput::default();let mouse=ButtonInput::default();let pad=Gamepad::default();
        settings.observe_capture(&keys,&mouse,Some(&pad),true);
        assert!(settings.blocked());
        settings.observe_capture(&keys,&mouse,Some(&pad),true);
        assert!(!settings.blocked());
        drop(settings);
        hud.update(&mut world,&view).unwrap();unlocked(&world,true,false);
    }

    #[test]
    fn partner_equipment_id_and_offer_are_localized_without_changing_canonical_values(){
        let mut world=World::new();
        world.insert_resource(cozy_menu::ForestBookLanguage(Language::De));
        let root=world.spawn_empty().id();
        let label=world.spawn((ChildOf(root),Text::new(""))).id();
        let metrics=world.spawn((ChildOf(root),Text::new(""))).id();
        let status=world.spawn((ChildOf(root),Text::new(""))).id();
        let reticle=world.spawn((ChildOf(root),Visibility::Hidden)).id();
        let hud=SplitHud{root,label,metrics,status,reticle};
        let identity=replica::WorldIdentity{epoch:1,profile:2};
        let binding=transport::SessionBinding::new(identity,3,4).unwrap();
        let foot=DVec3::Y*2000.; let heading=-DVec3::Z;
        let body=transport::BodyPose{foot_body:foot.to_array(),heading:heading.to_array(),camera_origin:(foot+DVec3::Y*1.68).to_array(),
            camera_forward:heading.to_array(),camera_up:DVec3::Y.to_array(),camera_right:heading.cross(DVec3::Y).to_array(),grounded:true,crouched:false};
        let mut view=SplitPartnerView{identity,binding,source:1,pose:body,host_pose:None,tool_id:"atem",tool_name:"Atem",
            shared_balance:12.5,shared_area_m2:3.25,paused:false,controls_ready:true};
        hud.update(&mut world,&view).unwrap();
        assert_eq!(world.get::<Text>(label).unwrap().0,"Spieler 2 · Atem");
        world.resource_mut::<cozy_menu::ForestBookLanguage>().0=Language::En;
        hud.update(&mut world,&view).unwrap();
        assert_eq!(world.get::<Text>(label).unwrap().0,"Player 2 · Breath");
        assert_eq!(view.tool_name,"Atem");
        for id in ["future-tool-id",""]{
            view.tool_id=id;
            hud.update(&mut world,&view).unwrap();
            assert_eq!(world.get::<Text>(label).unwrap().0,"Player 2 · Atem");
        }

        let mut settings=ControlSettings::default();
        rebind(&mut settings,A::MenuActivate,GamepadButton::C);
        let mut row=native_split_input::SplitPartnerShopRead{tool_id:"atem".into(),tool_name:"Atem".into(),price_euros:12.5,
            owned:true,can_purchase:false,confirm_purchase:false};
        assert_eq!(partner_quote_label(&row,&settings,Language::De,true),"Atem · 12,50 € · Im Besitz · C: ausrüsten");
        assert_eq!(partner_quote_label(&row,&settings,Language::En,true),"Breath · 12.50 € · Owned · C: equip");
        row.owned=false;
        assert!(partner_quote_label(&row,&settings,Language::En,true).ends_with("Purchase unavailable"));
        row.can_purchase=true;
        assert!(partner_quote_label(&row,&settings,Language::En,true).ends_with("C: prepare purchase"));
        row.confirm_purchase=true;
        assert!(partner_quote_label(&row,&settings,Language::En,true).ends_with("C again: confirm purchase"));
        assert!(partner_quote_label(&row,&settings,Language::En,false).ends_with("Controls locked"));
        row.tool_id="unknown".into();
        assert!(partner_quote_label(&row,&settings,Language::En,true).starts_with("Atem · 12.50"));
        row.tool_id.clear();
        assert!(partner_quote_label(&row,&settings,Language::En,true).starts_with("Atem · 12.50"));
        assert_eq!(row.price_euros,12.5);
        assert_eq!(row.tool_name,"Atem");
        row.price_euros=f64::NAN;
        assert_eq!(partner_quote_label(&row,&settings,Language::En,true),"No valid offer");
    }

    #[test]
    fn removing_owned_view_bits_preserves_menu_and_unrelated_layer(){
        assert_eq!(strip_split(RenderLayers::none()),RenderLayers::none());
        let ordinary=RenderLayers::from_layers(&[0,29]);
        let changed=ordinary.clone().with(PARTNER_BODY_LAYER).with(PRIMARY_EGO_LAYER).with(PRIMARY_ROAD_LAYER);
        assert_eq!(strip_split(changed),ordinary);
    }
}
