//! E292 selected local two-device input lease. The actual Host bridge remains
//! the only world/receipt owner. This resource contains physical device IDs,
//! neutral/modal gates and one bounded frame of input, never a body or wallet.
use super::*;
use cozy_menu::{ForestLocalSplitRead,ForestSplitPadChoice,ForestSplitPrimary};
use global_pad_input::{NativePadFrame,NativePadInput};
use control_settings::ControlSettings;
use transport::SessionBinding;

#[derive(Clone,Copy,Debug)]
struct Assignment{primary:ForestSplitPrimary,primary_entity:Option<Entity>,partner:Entity}
#[derive(Clone,Copy,Debug)]
struct PendingInput{binding:SessionBinding,source:u64,input:RuntimeInput}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum SplitPartnerMembership{Join,Leave}
#[derive(Clone,Copy,Debug)]
struct PendingMembership{world:replica::WorldIdentity,binding:Option<SessionBinding>,source:u64,kind:SplitPartnerMembership}
/// A priced actual current offer shown in the partner's own viewport.
/// No optimistic debit, purchase authority, or independent wallet.
#[derive(Clone,Debug,PartialEq)]
pub(super) struct SplitPartnerShopRead{
    pub tool_id:String,pub tool_name:String,pub price_euros:f64,pub owned:bool,pub can_purchase:bool,pub confirm_purchase:bool,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct ShopQuote{binding:SessionBinding,index:usize,generation:u64,price_bits:u64}

#[derive(Resource,Default)]
pub(super) struct NativeSplitInput{
    offer:Option<(bool,Option<u64>)>,assignment:Option<Assignment>,partner_gate:NativePadInput,
    primary_paused:bool,partner_paused:bool,partner_connected:bool,partner_ready:bool,disconnect_leave_pending:bool,
    last_binding:Option<SessionBinding>,pending:Option<PendingInput>,membership:Option<PendingMembership>,
    partner_shop_open:bool,partner_shop_index:Option<usize>,partner_quote:Option<ShopQuote>,partner_shop_read:Option<SplitPartnerShopRead>,
}
impl NativeSplitInput{
    pub(super) fn assigned(&self)->bool{self.assignment.is_some()}
    pub(super) fn primary_keyboard_mouse_enabled(&self)->bool{
        self.assignment.is_none_or(|a|matches!(a.primary,ForestSplitPrimary::KeyboardMouse))
    }
    pub(super) fn primary_accepts_pad(&self,entity:Entity)->bool{
        self.assignment.is_none_or(|a|a.primary_entity==Some(entity))
    }
    pub(super) fn primary_paused(&self)->bool{self.assignment.is_some()&&self.primary_paused}
    pub(super) fn partner_paused(&self)->bool{self.assignment.is_some()&&self.partner_paused}
    pub(super) fn partner_connected(&self)->bool{self.assignment.is_some()&&self.partner_connected}
    pub(super) fn partner_ready(&self)->bool{self.assignment.is_some()&&self.partner_ready}
    pub(super) fn devices_current(&self,world:&World)->bool{self.assignment.is_some_and(|a|
        world.get::<Gamepad>(a.partner).is_some()&&a.primary_entity.is_none_or(|entity|world.get::<Gamepad>(entity).is_some()))}
    pub(super) fn partner_shop_open(&self)->bool{self.assignment.is_some()&&self.partner_shop_open}
    pub(super) fn partner_shop_read(&self)->Option<&SplitPartnerShopRead>{self.partner_shop_read.as_ref()}
    fn close_shop(&mut self){self.partner_shop_open=false;self.partner_shop_index=None;self.partner_quote=None;self.partner_shop_read=None;}
    pub(super) fn toggle_primary_pause(&mut self){if self.assignment.is_some(){self.primary_paused=!self.primary_paused;}}
}
pub(super) fn set_offer(world:&mut World,can_choose:bool,resume_choice:Option<u64>){
    if let Some(mut input)=world.get_resource_mut::<NativeSplitInput>(){input.offer=Some((can_choose,resume_choice));}
}
pub(super) fn clear_offer(world:&mut World){
    if let Some(mut input)=world.get_resource_mut::<NativeSplitInput>(){input.offer=None;}
    world.remove_resource::<ForestLocalSplitRead>();
}
/// Only a current explicitly offered split choice may assign. No inference
/// from the first/active gamepad, no two owners for the same physical pad.
pub(super) fn assign(world:&mut World,primary:ForestSplitPrimary,partner_pad:u64)->Result<(),String>{
    if world.contains_resource::<NativeSessionPlay>()||!world.get_resource::<NativeSplitInput>().is_some_and(|s|
        s.assignment.is_none()&&s.offer.is_some_and(|(ready,_)|ready)){
        return Err("current local split input assignment unavailable".into());
    }
    let mut pads=world.query_filtered::<Entity,With<Gamepad>>();
    let actual=pads.iter(world).collect::<Vec<_>>();
    let partner=actual.iter().copied().find(|e|e.to_bits()==partner_pad).ok_or("selected partner controller no longer connected")?;
    let primary_entity=match primary{
        ForestSplitPrimary::KeyboardMouse=>None,
        ForestSplitPrimary::Gamepad(id) if id!=partner_pad=>Some(actual.iter().copied().find(|e|e.to_bits()==id).ok_or("selected primary controller no longer connected")?),
        _=>return Err("both players need different currently connected devices".into()),
    };
    let mut input=world.resource_mut::<NativeSplitInput>();
    input.assignment=Some(Assignment{primary,primary_entity,partner});input.close_shop();input.primary_paused=false;input.partner_paused=false;
    input.partner_connected=true;input.partner_ready=false;input.disconnect_leave_pending=false;input.last_binding=None;input.pending=None;input.membership=None;
    input.partner_gate.reset();
    if let Some(mut gate)=world.get_resource_mut::<NativePadInput>(){gate.reset();}
    Ok(())
}
/// After an accepted local leave, allow one explicit new physical partner
/// selection from the shared fieldbook. Reassignment never joins a body;
/// the new assigned pad must explicitly request membership after neutral.
pub(super) fn reassign_partner(world:&mut World,partner_pad:u64)->Result<(),String>{
    let play=world.get_resource::<NativeSessionPlay>().ok_or("actual local split Host unavailable")?;
    if !active_role(play)||play.bridge.local_partner_binding().is_some(){return Err("local partner must actually leave before reassignment".into());}
    let assignment=world.get_resource::<NativeSplitInput>().and_then(|s|s.assignment).ok_or("actual primary assignment unavailable")?;
    if assignment.primary_entity.is_some_and(|e|world.get::<Gamepad>(e).is_none()){
        return Err("primary controller is not currently connected".into());
    }
    let mut pads=world.query_filtered::<Entity,With<Gamepad>>();
    let partner=pads.iter(world).find(|e|e.to_bits()==partner_pad&&Some(*e)!=assignment.primary_entity)
        .ok_or("select a different currently connected controller")?;
    let mut s=world.resource_mut::<NativeSplitInput>();
    s.assignment=Some(Assignment{partner,..assignment});s.partner_connected=true;s.partner_paused=false;s.partner_ready=false;
    s.disconnect_leave_pending=false;s.partner_gate.reset();s.last_binding=None;s.pending=None;s.membership=None;s.close_shop();
    Ok(())
}
/// Tear down the physical lease, keeping only the explicit menu offer.
pub(super) fn clear(world:&mut World){
    if let Some(mut input)=world.get_resource_mut::<NativeSplitInput>(){
        let offer=input.offer;*input=NativeSplitInput{offer,..default()};
    }
    if let Some(mut gate)=world.get_resource_mut::<NativePadInput>(){gate.reset();}
}
fn neutral()->RuntimeInput{RuntimeInput{controls_enabled:false,..default()}}
fn active_role(play:&NativeSessionPlay)->bool{
    play.bridge.local_split_selected()&&play.bridge.role()==SessionRole::Host&&!play.bridge.hd_network_quarantined()
        &&play.bridge.fault().is_none()&&!play.fatal_visual&&play.bridge.extended_active_frame().is_none()
}
/// Current native read only: no unknown far/occluded geometry becomes Clear.
/// The independent selected owner still checks actual partner body/sweep/ray.
fn ready(world:&World,play:&NativeSessionPlay)->bool{
    // Same exact native pair terrain + current primary chart/actual original
    // near coverage witness as the authoritative dispatch, no independent
    // guessed remote/dual decor permission. Actual sweep/aim still belongs
    // to the single canonical Host actor lane.
    native_split::partner_scene_ready(world,play)&&native_split_camera::ready_for_input(world,play)
}
fn equipment_cycle(play:&NativeSessionPlay,pad:NativePadFrame)->Option<RuntimeInput>{
    if !pad.previous_tool&&!pad.next_tool{return None;}
    let read=play.bridge.local_partner_equipment_snapshot()?;
    if play.bridge.source_sequence()!=Some(read.source_sequence){return None;}
    let n=read.offers.len();if n==0{return None;}
    let selected=usize::from(read.equipped.index);if selected>=n{return None;}
    let next=(1..n).map(|offset|if pad.previous_tool{(selected+n-offset)%n}else{(selected+offset)%n})
        .find(|&index|read.owned(index)&&read.offer(index).is_some())?;
    // Only an actual already-owned offer; no purchase, no heat or motion in
    // this command frame. The core compares its current equipment generation.
    Some(RuntimeInput{controls_enabled:false,shop_open:true,shop_allowed:true,shop:Some(ShopAction::Select(next)),..default()})
}
/// Update the actor-local shop from the canonical current shared equipment
/// snapshot, and return a command only from an explicit fresh physical edge.
fn shop_action(input:&mut NativeSplitInput,play:&NativeSessionPlay,binding:SessionBinding,frame:Option<NativePadFrame>)->Option<RuntimeInput>{
    if !input.partner_shop_open{return None;}
    input.partner_shop_read=None;
    let Some(read)=play.bridge.local_partner_equipment_snapshot().filter(|s|play.bridge.source_sequence()==Some(s.source_sequence))else{
        input.partner_quote=None;input.partner_shop_read=None;return None;
    };
    let n=read.offers.len();if n==0{input.partner_quote=None;input.partner_shop_read=None;return None;}
    let Some(mut index)=input.partner_shop_index.filter(|i|read.offer(*i).is_some())
        .or_else(||read.offer(usize::from(read.equipped.index)).map(|_|usize::from(read.equipped.index)))
        .or_else(||(0..n).find(|&i|read.offer(i).is_some()))else{
            input.partner_quote=None;input.partner_shop_read=None;return None;
        };
    let cycling=frame.is_some_and(|f|f.previous_tool||f.next_tool);
    if let Some(frame)=frame.filter(|f|f.previous_tool||f.next_tool){
        index=(1..n).map(|offset|if frame.previous_tool{(index+n-offset)%n}else{(index+offset)%n})
            .find(|&i|read.offer(i).is_some()).unwrap_or(index);
        input.partner_quote=None;
    }
    input.partner_shop_index=Some(index);
    let offer=read.offer(index)?;
    let tool=play.bridge.economy()?.tools().get(index)?;
    if !offer.price.is_finite()||offer.price<0.||!read.balance.is_finite()||read.balance<0.{
        input.partner_quote=None;input.partner_shop_read=None;return None;
    }
    let owned=read.owned(index);
    let can_purchase=!owned&&read.balance>=offer.price;
    let quote=ShopQuote{binding,index,generation:read.equipped.generation,price_bits:offer.price.to_bits()};
    if input.partner_quote.is_some_and(|q|q!=quote)||!can_purchase{input.partner_quote=None;}
    let command=if !cycling&&frame.is_some_and(|f|f.menu_activate){
        if owned{Some(ShopAction::Select(index))}
        else if can_purchase&&input.partner_quote==Some(quote){Some(ShopAction::PurchaseAndSelect(index))}
        else if can_purchase{input.partner_quote=Some(quote);input.partner_gate.disarm();None}
        else{None}
    }else{None};
    if let Some(command)=command{
        input.close_shop();input.partner_gate.disarm();
        return Some(RuntimeInput{controls_enabled:false,shop_open:true,shop_allowed:true,shop:Some(command),..default()});
    }
    input.partner_shop_read=Some(SplitPartnerShopRead{tool_id:tool.id.clone(),tool_name:tool.name.clone(),price_euros:offer.price,owned,can_purchase,
        confirm_purchase:input.partner_quote==Some(quote)});
    None
}
/// The same actual local binding snapshot for input and read-only P2 hints.
/// P2 has its own explicit device assignment, independent of P1's selected
/// input method. Both paths use the identical default when no owner exists.
pub(super) fn split_controls_read(world:&World)->ControlSettings{
    world.get_resource::<ControlSettings>().cloned().unwrap_or_default()
}
/// Exact shared physical input barrier, for the existing sampler and HUD.
/// This is distinct from the partner's scene/body readiness or own pause:
/// Pause and Leave are intentionally allowed while that scene is waiting.
pub(super) fn split_shared_input_gate(world:&mut World,settings:&ControlSettings)->(bool,bool){
    let shared_modal=settings.blocked()||world.get_resource::<NativeControlGate>().is_some_and(NativeControlGate::blocked)
        ||native_loading::input_blocked(world)||world.get_resource::<cozy_menu::FieldState>().is_some_and(|s|!s.is_hidden());
    let focused={let mut w=world.query_filtered::<&Window,With<PrimaryWindow>>();w.single(world).ok().is_some_and(|v|v.focused)};
    (focused,shared_modal)
}
/// Sample once after the central primary input/map sample. The selected
/// partner ID cannot be stolen by primary activity or silently reassigned.
pub(super) fn sample(world:&mut World){
    world.resource_scope(|world,mut input:Mut<NativeSplitInput>|{
        input.pending=None;input.membership=None;
        if let Some((can_choose,resume_choice))=input.offer{
            // Names and stable sorted choices are needed only by the actual
            // visible device chooser, not every ordinary solo/split frame.
            let mut pads=world.query::<(Entity,&Gamepad,Option<&Name>)>();
            let mut devices:Vec<_>=pads.iter(world).map(|(e,_,name)|(e,name.map_or("Controller",Name::as_str).chars()
                .filter(|c|!c.is_control()).take(28).collect::<String>())).collect();
            devices.sort_by_key(|(e,_)|e.to_bits());
            let can_reassign_partner=input.assignment.is_some_and(|a|a.primary_entity.is_none_or(|e|world.get::<Gamepad>(e).is_some()))
                &&world.get_resource::<NativeSessionPlay>().is_some_and(|p|active_role(p)&&p.bridge.local_partner_binding().is_none());
            let read=ForestLocalSplitRead{can_choose,resume_choice,can_reassign_partner,active_primary:input.assignment.map(|a|a.primary),pads:devices.iter().enumerate().take(16).map(|(i,(e,name))|
                ForestSplitPadChoice{id:e.to_bits(),label:format!("{} · {}",i+1,name)}).collect()};
            if let Some(mut old)=world.get_resource_mut::<ForestLocalSplitRead>(){old.set_if_neq(read);}
            else{world.insert_resource(read);}
        }else{world.remove_resource::<ForestLocalSplitRead>();}
        let Some(assignment)=input.assignment else{return;};
        let settings=split_controls_read(world);
        let (focused,shared_modal)=split_shared_input_gate(world,&settings);
        let now_connected=world.get::<Gamepad>(assignment.partner).is_some();
        if !now_connected&&input.partner_connected{
            input.partner_paused=true;input.partner_gate.reset();input.close_shop();input.disconnect_leave_pending=true;
        }
        input.partner_connected=now_connected;
        // Extract immutable actual canonical owner/scene frontiers first.
        let Some(play)=world.get_resource::<NativeSessionPlay>()else{input.partner_gate.disarm();return;};
        if !active_role(play){input.partner_gate.disarm();input.partner_ready=false;input.close_shop();return;}
        let Some(world_id)=play.bridge.extended_world_identity()else{return;};
        let Some(source)=play.bridge.source_sequence()else{return;};
        let binding=play.bridge.local_partner_binding();
        if input.disconnect_leave_pending{
            if let Some(binding)=binding{
                // Release the actual present participant on a real device
                // disappearance; do not retain its invisible collision or
                // near-scene tether. The edge is consumed exactly once on
                // the same binding/source, not a new silent assignment.
                input.membership=Some(PendingMembership{world:world_id,binding:Some(binding),source,kind:SplitPartnerMembership::Leave});
                input.pending=Some(PendingInput{binding,source,input:neutral()});input.partner_ready=false;
                return;
            }
            input.disconnect_leave_pending=false;
        }
        let current_ready=binding.is_some()&&ready(world,play);
        if input.last_binding!=binding||input.partner_ready!=current_ready{
            // No held heat/jump survives a newly established body/source or
            // disappearance/recovery of its actual presentation.
            input.partner_gate.disarm();input.close_shop();input.last_binding=binding;
        }
        input.partner_ready=current_ready;
        if !focused||shared_modal||!current_ready{input.close_shop();}
        let dt=world.resource::<Time>().delta_secs_f64();
        let pad=world.get::<Gamepad>(assignment.partner).map(|p|(assignment.partner,p));
        let own_shop=input.partner_shop_open;
        // Explicit P2 assignment is independent of the global P1 preference;
        // shared capture/revision and real device/focus still require neutral.
        let frame=input.partner_gate.sample_split_mapped(pad,focused,true,shared_modal,own_shop,dt,&settings);
        let Some(frame)=frame else{
            if let Some(binding)=binding{
                if current_ready&&input.partner_shop_open&&!input.partner_paused{let _=shop_action(&mut input,play,binding,None);}
                input.pending=Some(PendingInput{binding,source,input:neutral()});
            }
            return;
        };
        if frame.split_join_leave{
            let kind=if binding.is_some(){SplitPartnerMembership::Leave}else{SplitPartnerMembership::Join};
            input.membership=Some(PendingMembership{world:world_id,binding,source,kind});
            input.partner_paused=false;input.close_shop();
        }else if frame.pause&&binding.is_some(){input.partner_paused=!input.partner_paused;input.close_shop();}
        if let Some(binding)=binding{
            let input_frame=if !current_ready||input.partner_paused||shared_modal||frame.pause||frame.split_join_leave||frame.open_journal||frame.open_map{
                neutral()
            }else if frame.open_shop{
                if input.partner_shop_open{input.close_shop();}
                else{input.partner_shop_open=true;let _=shop_action(&mut input,play,binding,None);}
                neutral()
            }else if input.partner_shop_open{
                if frame.menu_back{input.close_shop();input.partner_gate.disarm();neutral()}
                else{shop_action(&mut input,play,binding,Some(frame)).unwrap_or_else(neutral)}
            }else if frame.previous_tool||frame.next_tool{
                equipment_cycle(play,frame).unwrap_or_else(neutral)
            }else{RuntimeInput{movement:frame.movement,heat_held:frame.heat_held,controls_enabled:true,..default()}};
            input.pending=Some(PendingInput{binding,source,input:input_frame});
        }
    });
}
/// A camera/layout can become invalid between PreUpdate input sampling and
/// dispatch. Drop that presentation lease and require a neutral P2 device
/// before the next valid visual pair arms; never replay held input.
pub(super) fn invalidate_visual(world:&mut World){
    if let Some(mut input)=world.get_resource_mut::<NativeSplitInput>(){
        input.pending=None;input.partner_ready=false;input.partner_gate.disarm();input.close_shop();
    }
}
/// One current physical frame for the actual same-world local participant.
/// Never replay an old held trigger/pose after a source/binding change.
pub(super) fn take_partner_frame(world:&mut World,play:&NativeSessionPlay)->Option<RuntimeInput>{
    let read=world.get_resource_mut::<NativeSplitInput>()?.pending.take()?;
    (active_role(play)&&play.bridge.local_partner_binding()==Some(read.binding)&&play.bridge.source_sequence()==Some(read.source))
        .then_some(read.input)
}
pub(super) fn take_membership(world:&mut World,play:&NativeSessionPlay)->Option<SplitPartnerMembership>{
    let mut input=world.get_resource_mut::<NativeSplitInput>()?;
    let read=input.membership.take()?;
    if active_role(play)&&play.bridge.extended_world_identity()==Some(read.world)&&play.bridge.local_partner_binding()==read.binding
        &&play.bridge.source_sequence()==Some(read.source){
        if read.kind==SplitPartnerMembership::Leave{input.disconnect_leave_pending=false;}
        Some(read.kind)
    }else{None}
}

#[cfg(test)]
mod inactive_split_tests {
    use super::*;
    #[test]
    fn no_split_offer_removes_stale_device_choices_without_active_session_resources() {
        let mut world=World::new();
        world.insert_resource(NativeSplitInput::default());
        world.insert_resource(ForestLocalSplitRead::default());
        sample(&mut world);
        assert!(world.get_resource::<ForestLocalSplitRead>().is_none());
        let input=world.resource::<NativeSplitInput>();
        assert!(input.pending.is_none()&&input.membership.is_none());
        assert!(world.get_resource::<ControlSettings>().is_none());
    }
}
