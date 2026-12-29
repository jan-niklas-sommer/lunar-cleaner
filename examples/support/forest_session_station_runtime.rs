//! Actual station review/confirmation in the existing fieldbook industry
//! dispatch. No separate buyer, clock, ledger, FrostSurface or new menu.
use super::*;
use crate::global_extended_checkpoint::station::{self as rules,StationAuthorityRead,StationPurchaseIntent,StationQuoteStatus,StationStage};
use crate::native_station::{NativeStationInspection,NativeStationQuote};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
struct ReviewStamp{world:replica::WorldIdentity,source:u64,current:StationStage,target:StationStage,rank:u8,balance:u64,price:u64}
#[derive(Clone,Copy)]
struct Review{world:replica::WorldIdentity,target:StationStage,serial:u64,preview:Option<(ReviewStamp,NativeStationQuote)>}
/// Ephemeral UI review nonce only, never a shared paid order ID or a physical
/// site/authorization token. The actual click rechecks the current site.
#[derive(Resource,Default)]
pub(super) struct NativeStationUi{next_review:u64,review:Option<Review>}
impl NativeStationUi{fn clear(&mut self){self.review=None;}}
pub(super) fn clear(world:&mut World){if let Some(mut ui)=world.get_resource_mut::<NativeStationUi>(){ui.clear();}}
pub(super) fn is_command(c:Command)->bool{matches!(c,Command::QuoteStation{..}|Command::ConfirmStation{..})}
fn stage(v:u8)->Option<StationStage>{match v{1=>Some(StationStage::Workshop),2=>Some(StationStage::Hangar),_=>None}}
fn wire(v:StationStage)->u8{match v{StationStage::Base=>0,StationStage::Workshop=>1,StationStage::Hangar=>2}}
fn name(v:StationStage)->&'static str{match v{StationStage::Base=>"Basis",StationStage::Workshop=>"Werkstatt",StationStage::Hangar=>"Hangar"}}
fn next(v:StationStage)->Option<StationStage>{match v{StationStage::Base=>Some(StationStage::Workshop),StationStage::Workshop=>Some(StationStage::Hangar),StationStage::Hangar=>None}}
fn current_stamp(world:&World,target:StationStage)->Result<ReviewStamp,String>{
    let play=world.get_resource::<NativeSessionPlay>().ok_or("Keine echte Station-Sitzung.")?;
    let owner=world.get_resource::<ExtendedSessionOwner>().ok_or("Kein echter Station-Besitzer.")?;
    if play.bridge.role()!=SessionRole::Solo||play.bridge.station_solo_pending()||owner.station_activation_pending()
        ||play.fatal_visual||play.bridge.fault().is_some()||owner.fault().is_some(){return Err("Originalstation nicht aktuell freigegeben.".into());}
    let read=owner.station_read(&play.bridge)?;let selection=owner.station_selection().ok_or("Originalstation nicht ausgewaehlt.")?;
    let price=selection.price(target).ok_or("Kein echter Station-Preis.")?;
    Ok(ReviewStamp{world:read.world(),source:read.source_sequence(),current:read.paid_stage(),target,rank:read.engineering_rank(),balance:read.balance().to_bits(),price:price.to_bits()})
}
fn local_ready(world:&World)->bool{
    let (Some(play),Some(owner),Some(pilot),Some(view),Some(stream))=(world.get_resource::<NativeSessionPlay>(),world.get_resource::<ExtendedSessionOwner>(),
        world.get_resource::<Pilot>(),world.get_resource::<WorldView>(),world.get_resource::<GlobalStreamRender>())else{return false;};
    let movement=play.bridge.runtime().movement();
    let plan=native_homebase::ready_plan_with_owner(world,&play.bridge,owner);
    let paid=owner.station_read(&play.bridge).ok().map(|r|r.paid_stage());
    play.bridge.role()==SessionRole::Solo&&!play.bridge.station_solo_pending()&&!owner.station_activation_pending()&&play.bridge.extended_active_frame().is_some()
        &&!play.fatal_visual&&play.bridge.fault().is_none()&&owner.fault().is_none()&&play.history_ready&&play.snow_ready&&stream.observers_ready()
        &&view.center.is_some()&&play.object_scene_frame==Some(pilot.frame)&&play.object_stamp.is_some()
        &&play.bridge.confirmed_object_read().and_then(|r|r.presentation_stamp())==play.object_stamp
        &&movement.grounded()&&!movement.swimming()&&!play.bridge.station_solo_seated()
        &&!world.get_resource::<fleet::Fleet>().is_some_and(|f|f.seated()||f.garage_open())
        &&plan.zip(paid).is_some_and(|(plan,paid)|view.support.normal_vehicle_support_ready(plan,paid.paid_wings().len()))
        &&normal_body_current(play,pilot,stream,world.get_resource::<GlobalDecorBridge>(),world.get_resource::<VerifiedOwnerTreeBank>(),
            world.get_resource::<native_owner_trees::NativeOwnerTreeCollision>(),world.get_resource::<native_fleet::NativeFleetFrame>(),world.get_resource::<fleet::Fleet>(),
            world.get_resource::<global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank>(),world.get_resource::<native_fleet::NativeFleetOriginals>())
}
fn prelim(world:&World,target:StationStage)->Result<NativeStationQuote,String>{
    let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();
    let read=owner.station_read(&play.bridge)?;
    let quote=rules::quote_station(owner.station_selection().ok_or("Originalstationsprofil fehlt")?,target,Some(&read),None,StationQuoteStatus::AwaitingAsset);
    Ok(NativeStationQuote{quote,checked_tiles:None,physical_ready:false})
}
/// Only after an explicit review of the real next stage. Source/neutral
/// hidden-root staging is isolated; canonical geometry/Frost/owner remains.
fn refresh(world:&mut World,target:StationStage)->Result<NativeStationQuote,String>{
    let mut preliminary=prelim(world,target)?;
    if preliminary.quote.status!=StationQuoteStatus::AwaitingAsset{return Ok(preliminary);}
    if !local_ready(world){preliminary.quote.status=StationQuoteStatus::AwaitingBase;return Ok(preliminary);}
    if !world.contains_resource::<NativeStationInspection>(){return Err("Echte Originalstations-Szene fehlt.".into());}
    let staged=world.resource_scope(|world,play:Mut<NativeSessionPlay>|world.resource_scope(|world,owner:Mut<ExtendedSessionOwner>|
        world.resource_scope(|world,mut inspection:Mut<NativeStationInspection>|inspection.stage_hidden_original(world,&play,&owner,target))))?;
    if !staged{return Ok(preliminary);}
    // Play/owner are installed again for the actual occupancy, deck, source,
    // frozen terms, tile mask and paid chassis witness; no scoped-out owner.
    world.resource_scope(|world,mut inspection:Mut<NativeStationInspection>|{
        let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();let read=owner.station_read(&play.bridge)?;
        inspection.quote(world,play,Some(&read),target)
    })
}
fn confirm(world:&mut World,review:Review,target:StationStage,serial:u64,identity:replica::WorldIdentity)->Result<String,String>{
    let (shown,quote)=review.preview.ok_or("Originalstationsangebot noch nicht geprueft.")?;
    if review.world!=identity||review.target!=target||review.serial!=serial||!quote.physical_ready||quote.quote.status!=StationQuoteStatus::AwaitingSupportAndCheckpoint
        ||current_stamp(world,target)?!=shown||!local_ready(world){return Err("Originalstationsangebot nicht mehr aktuell; erneut pruefen.");}
    // Fresh actual same-frame physical witness; the old UI token cannot be
    // used as terrain, occupancy, ownership, price or payment proof.
    let (plan,frame)={let play=world.resource::<NativeSessionPlay>();
        (native_homebase::ready_plan(world,&play.bridge).cloned().ok_or("Aktueller Originalbasis-Nachweis fehlt")?,world.resource::<Pilot>().frame)};
    let witness=world.resource_scope(|world,mut inspection:Mut<NativeStationInspection>|{
        let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();let read=owner.station_read(&play.bridge)?;
        inspection.current_physical_witness(world,play,&read,target)
    })?;
    // There is no intervening simulation or scene operation. Scope the real
    // Play, owner, view/support, and inspection out once. Prepare all already
    // validated support/visibility effects BEFORE admitting any paid intent.
    let receipt=world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|world.resource_scope(|world,mut owner:Mut<ExtendedSessionOwner>|
        world.resource_scope(|world,mut view:Mut<WorldView>|world.resource_scope(|world,mut inspection:Mut<NativeStationInspection>|{
            let publication={let read=owner.station_read(&play.bridge)?;
                inspection.prepare_publication_current(world,&mut view,&plan,&read,&witness,target,frame)?};
            let intent={let read=owner.station_read_for_publication(&play.bridge,Some(&publication))?;
                StationPurchaseIntent::admit(owner.station_selection().ok_or("Originalstationsprofil fehlt")?,target,&read,witness)?};
            let receipt=owner.purchase_local_station(&mut play.bridge,intent,publication)?;
            // Actual paid original support/reveal is committed. Keep the
            // movement/heat/save read closed until new visible propagation
            // and existing station/base support mirror certify it again.
            view.center=None;play.normal_foot_ready=None;play.normal_station_parked=None;
            play.object_scene_frame=None;play.object_stamp=None;
            Ok::<_,String>(receipt)
        }))))?;
    Ok(format!("{} verbindlich gekauft: {:.2} EUR. Originalmodell und Kontakte werden bestaetigt.",name(receipt.target()),receipt.euros()))
}
fn status_text(q:NativeStationQuote)->String{
    use StationQuoteStatus::*;
    match q.quote.status{
        AuthorityUnavailable|ForeignSelection|InvalidTarget=>"Originalstation nicht aktuell".into(),AlreadyOwned=>"Bereits gebaut".into(),MissingWorkshop=>"Werkstatt zuerst".into(),
        MissingEngineering=>"Engineering Rang 1 noetig".into(),InsufficientFunds=>"Zu wenig Guthaben".into(),AwaitingActualFrame=>"Echte Spielrunde abwarten".into(),
        AwaitingBase=>"Auf der freien Basis stehen".into(),AwaitingAsset=>"Originalmodell laedt".into(),AwaitingTerrainFit=>"Originalfundament passt hier nicht".into(),
        RetainedSnow=>"Bauflaeche ganz freischmelzen".into(),CheckingSnow=>"Echte Schneeflaeche wird geprueft".into(),Occupied=>"Bauflaeche oder Basis belegt".into(),
        AwaitingSupportAndCheckpoint if q.physical_ready=>"Bauplatz geprueft; Kauf bestaetigen".into(),
        AwaitingSupportAndCheckpoint=>"Aktueller Stuetznachweis fehlt".into(),Ready=>"Bestaetigte echte Transaktion".into(),
    }
}
fn update_review(world:&mut World,ui:&mut NativeStationUi)->Result<(),String>{
    let Some(review)=ui.review else{return Ok(());};let current=current_stamp(world,review.target)?;
    if current.world!=review.world||next(current.current)!=Some(review.target){ui.clear();return Ok(());}
    // An already positively reviewed unchanged physical preview is merely
    // display state. Recheck all real physical proofs on its actual click.
    // Keep progressing bounded tile scans or pending asset loading each
    // actual frame, but never repeatedly scan a terminal unchanged result.
    if let Some((stamp,preview))=review.preview{
        if stamp==current&&((preview.physical_ready||matches!(preview.quote.status,StationQuoteStatus::RetainedSnow|StationQuoteStatus::AwaitingTerrainFit))&&local_ready(world)
            ||matches!(preview.quote.status,StationQuoteStatus::MissingEngineering|StationQuoteStatus::InsufficientFunds)){return Ok(());}
    }
    let preview=refresh(world,review.target)?;
    if let Some(real)=ui.review.as_mut(){real.preview=Some((current,preview));}Ok(())
}
/// Called within the real existing external dispatch after Fleet, before the
/// sole finalizer. The existing IndustryInput owns exactly one command; no
/// second input queue or purchase callback is introduced here.
pub(super) fn dispatch(world:&mut World,pending:Option<(replica::WorldIdentity,Command)>,other_command:bool){
    if !world.contains_resource::<NativeStationUi>(){return;}
    let allowed=world.get_resource::<ExtendedSessionOwner>().is_some_and(|o|o.station_selection().is_some()&&!o.station_activation_pending())
        &&world.get_resource::<NativeSessionPlay>().is_some_and(|p|!p.bridge.station_solo_pending())
        &&world.get_resource::<cozy_menu::FieldState>().is_some_and(|p|!p.is_hidden()&&p.page==cozy_menu::Page::Industry);
    if !allowed||other_command{clear(world);if pending.is_some(){notice(world,Err("Originalstation nicht aktuell verfuegbar.".into()),false);}return;}
    world.resource_scope(|world,mut ui:Mut<NativeStationUi>|{
        if let Some((identity,command))=pending{
            match command{
                Command::QuoteStation{target}=>{
                    let result=(||->Result<(),String>{let target=stage(target).ok_or("Unbekannte Originalstationsstufe")?;
                        let actual=current_stamp(world,target)?;
                        if actual.world!=identity||next(actual.current)!=Some(target){return Err("Veraltete Originalstationsauswahl.".into());}
                        ui.next_review=ui.next_review.checked_add(1).ok_or("Originalstations-Angebotsgrenze erreicht")?;
                        ui.review=Some(Review{world:identity,target,serial:ui.next_review,preview:None});Ok(())})();
                    if let Err(e)=result{ui.clear();notice(world,Err(e),false);return;}
                    notice(world,Ok("Originalbauplatz wird geprueft. Erst ein eigener bestaetigter Klick kann kaufen.".into()),false);
                },
                Command::ConfirmStation{target,review}=>{
                    let result=ui.review.take().ok_or("Kein aktuelles Originalstationsangebot.".to_owned()).and_then(|current|
                        confirm(world,current,stage(target).ok_or("Unbekannte Originalstationsstufe")?,review,identity));
                    notice(world,result,true);return;
                },_=>return,
            }
        }
        if let Err(e)=update_review(world,&mut ui){ui.clear();notice(world,Err(e),false);}
    })
}
/// Same existing menu resource. Actual canonical paid stage and exact frozen
/// price; a physically reviewed UI option is only an invitation to recheck.
pub(super) fn options(world:&World)->Option<(String,Vec<ForestIndustryOption>)>{
    let play=world.get_resource::<NativeSessionPlay>()?;let owner=world.get_resource::<ExtendedSessionOwner>()?;
    let selection=owner.station_selection()?;let paid=owner.station_read(&play.bridge).ok()?.paid_stage();
    let summary=format!("Station: {} | {:.2} EUR\nAuf der Originalbasis kaufen.\nWerkstatt/Hangar: echte Bauflaechen.",name(paid),play.bridge.economy()?.balance());
    let Some(target)=next(paid) else{return Some((summary,Vec::new()));};let stamp=current_stamp(world,target).ok();
    let preliminary=prelim(world,target).ok()?;let requested=world.get_resource::<NativeStationUi>()?.review.filter(|r|r.world==owner.world_identity()&&r.target==target);
    let current=requested.and_then(|r|r.preview.filter(|(shown,_)|Some(*shown)==stamp).map(|(_,q)|(r,q)));
    let shown=current.map_or(preliminary,|(_,q)|q);
    let confirm=current.filter(|(_,q)|q.physical_ready&&q.quote.status==StationQuoteStatus::AwaitingSupportAndCheckpoint);
    let pending=world.get_resource::<IndustryInput>().is_some_and(|i|i.pending.is_some());
    let enabled=!pending&&stamp.is_some()&&(confirm.is_some()||matches!(preliminary.quote.status,StationQuoteStatus::AwaitingActualFrame|StationQuoteStatus::AwaitingAsset));
    let price=selection.price(target)?;
    let detail=match shown.checked_tiles{Some((done,total))=>format!("{price:.2} EUR | {done}/{total} Schneefelder"),None=>format!("{price:.2} EUR | Originale Erweiterung")};
    let command=confirm.map_or(Command::QuoteStation{target:wire(target)},|(r,_)|Command::ConfirmStation{target:wire(target),review:r.serial});
    Some((summary,vec![ForestIndustryOption{title:format!("{} bauen",name(target)),detail,availability:status_text(shown),enabled,command}]))
}
