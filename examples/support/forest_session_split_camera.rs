//! E292: presentation-only local split, one actual world and Pilot rebase.
//! The existing owner provides confirmed body/equipment/balance. No second
//! App, simulation, listener, sky/weather owner or independently guessed pose.
use super::*;
use bevy::{
    camera::{Hdr,Exposure,Viewport,RenderTarget,ClearColorConfig,visibility::RenderLayers},
    core_pipeline::tonemapping::Tonemapping,light::Skybox,pbr::DistanceFog,post_process::bloom::Bloom,
    render::view::{ColorGrading,Msaa},ui::UiTargetCamera,window::WindowRef,
};
use global_player_avatar::{GlobalPlayerAvatar,HOST_BODY_ASSET,GUEST_BODY_ASSET};
use cozy_hud::brand;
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
    entity:Entity,window:Entity,size:UVec2,perspective:PerspectiveProjection,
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
        let (window,size)={
            let mut query=world.query_filtered::<(Entity,&Window),With<PrimaryWindow>>();
            let (entity,window)=query.single(world).map_err(|_|"local split requires exactly one PrimaryWindow")?;
            if !window.width().is_finite()||!window.height().is_finite()||window.width()<640.||window.height()<480.{
                return Err("local split needs at least 640x480 logical screen pixels".into());
            }
            (entity,UVec2::new(window.physical_width(),window.physical_height()))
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
        Ok(Self{entity,window,size,perspective,order,viewport,layers,clear,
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
        let input=world.get_resource::<native_split_input::NativeSplitInput>();
        let shop_open=input.is_some_and(|input|input.partner_shop_open());
        let title=format!("{} · {}",lang.text("Spieler 2","Player 2"),view.tool_name);
        let activity=if view.paused{lang.text("Pausiert","Paused")}else if view.controls_ready{lang.text("Bereit","Ready")}
            else{lang.text("Eingabe gesperrt","Controls locked")};
        let metrics=format!("{} {}\n{} {} m²",
            lang.text("Teamkasse","Shared funds"),lang.plain_decimal(view.shared_balance,2),
            lang.text("Aufgetaut","Thawed"),lang.plain_decimal(view.shared_area_m2,2));
        let near=lang.text("Lokaler Koop · zu Fuß","Local co-op · on foot");
        let text=if shop_open{
            let quote=input.and_then(|i|i.partner_shop_read()).map_or_else(
                ||lang.text("Werkzeugangebot wird bestätigt …","Awaiting confirmed tool offer …").to_owned(),
                |row|{
                    let status=if row.owned{lang.text("Im Besitz · A: ausrüsten","Owned · A: equip")}
                        else if !row.can_purchase{lang.text("Kauf nicht bereit","Purchase unavailable")}
                        else if row.confirm_purchase{lang.text("A erneut: Kauf bestätigen","A again: confirm purchase")}
                        else{lang.text("A: Kauf vorbereiten","A: prepare purchase")};
                    if row.price_euros.is_finite()&&row.price_euros>=0.{
                        format!("{} · {:.2} € · {}",row.tool_name,row.price_euros,status)
                    }else{lang.text("Kein gültiges Angebot","No valid offer").to_owned()}
                });
            format!("{}\n{}\n{}",quote,lang.text("LB/RB: Werkzeug · A: wählen/bestätigen · B: schließen","LB/RB: tool · A: select/confirm · B: close"),near)
        }else{
            format!("{} · {}\n{}",activity,lang.text("Start: Pause · Select: beitreten/verlassen · DPad rechts: Werkzeuge","Start: pause · Select: join/leave · DPad right: tools"),near)
        };
        for (entity,next) in [(self.label,title),(self.metrics,metrics),(self.status,text)]{
            let mut label=world.get_mut::<Text>(entity).ok_or("local partner HUD text unavailable")?;
            if label.0!=next{label.0=next;}
        }
        let visible=if view.controls_ready&&!view.paused&&!shop_open{Visibility::Inherited}else{Visibility::Hidden};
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
    for entity in nodes{if world.get_entity(entity).is_ok(){world.entity_mut(entity).insert(SceneContactTag::Ignore);}}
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
        world.get_mut::<Camera>(primary.entity).ok_or("actual primary camera vanished")?.viewport=Some(top);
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
            entity.insert((transform,GlobalTransform::from(transform),Projection::Perspective(primary.perspective),partner_layers));
            if let Some(mut camera)=entity.get_mut::<Camera>(){
                camera.order=partner_order;camera.viewport=Some(bottom);camera.is_active=true;
                camera.clear_color=primary.clear;
            }else{return Err("local partner Camera component missing".into());}
            if primary.hdr{entity.insert(Hdr);}else{entity.remove::<Hdr>();}
            if let Some(value)=primary.msaa{entity.insert(value);}else{entity.remove::<Msaa>();}
            if let Some(value)=primary.tone{entity.insert(value);}else{entity.remove::<Tonemapping>();}
            if let Some(value)=primary.exposure{entity.insert(value);}
            if let Some(value)=primary.grading{entity.insert(value);}
            if let Some(value)=primary.fog{entity.insert(value);}else{entity.remove::<DistanceFog>();}
            if let Some(value)=primary.bloom.filter(|_|primary.hdr&&view.controls_ready){
                entity.insert(value);
            }else{entity.remove::<Bloom>();}
            // Same actual cubemap handle; no other sky generator or lighting authority.
            if let Some(value)=primary.sky.filter(|_|view.controls_ready){entity.insert(value);}else{entity.remove::<Skybox>();}
        }
        if view.controls_ready{self.sync_avatars(world,frame,&view)?;}else{self.hide_avatars(world);}
        self.sync_layers(world,primary.entity)?;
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
    #[test]
    fn removing_owned_view_bits_preserves_menu_and_unrelated_layer(){
        assert_eq!(strip_split(RenderLayers::none()),RenderLayers::none());
        let ordinary=RenderLayers::from_layers(&[0,29]);
        let changed=ordinary.clone().with(PARTNER_BODY_LAYER).with(PRIMARY_EGO_LAYER).with(PRIMARY_ROAD_LAYER);
        assert_eq!(strip_split(changed),ordinary);
    }
}
