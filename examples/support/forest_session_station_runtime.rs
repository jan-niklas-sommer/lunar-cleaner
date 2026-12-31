//! Actual station review/confirmation in the existing fieldbook industry
//! dispatch. No separate buyer, clock, ledger, FrostSurface or new menu.
use super::*;
use crate::global_extended_checkpoint::station::{self as rules,StationAuthorityRead,StationPurchaseIntent,StationQuoteStatus,StationStage};
use crate::native_station::{CombinedStationScene,NativeStationInspection,NativeStationQuote,station_purchase_role};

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
fn name(v:StationStage,lang:Language)->&'static str{match v{StationStage::Base=>lang.text("Basis","Base"),StationStage::Workshop=>lang.text("Werkstatt","Workshop"),StationStage::Hangar=>"Hangar"}}
fn next(v:StationStage)->Option<StationStage>{match v{StationStage::Base=>Some(StationStage::Workshop),StationStage::Workshop=>Some(StationStage::Hangar),StationStage::Hangar=>None}}
fn current_stamp(world:&World,target:StationStage)->Result<ReviewStamp,String>{
    let play=world.get_resource::<NativeSessionPlay>().ok_or("Keine echte Station-Sitzung.")?;
    let owner=world.get_resource::<ExtendedSessionOwner>().ok_or("Kein echter Station-Besitzer.")?;
    if play.bridge.role()==SessionRole::Host&&(play.bridge.host_industry_topology_locked()||play.bridge.host_industry_topology_binding().is_some()){
        return Err("Originalstation: Werkstatt/Hangar nur ohne verbundenen Mitspieler bauen.".into());
    }
    if !station_purchase_role(&play.bridge,owner)||play.fatal_visual{return Err("Originalstation nicht aktuell freigegeben.".into());}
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
    station_purchase_role(&play.bridge,owner)&&play.bridge.extended_active_frame().is_some()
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
    let combined=world.resource::<NativeSessionPlay>().bridge.role()==SessionRole::Host;
    if combined{
        if !world.contains_resource::<CombinedStationScene>(){return Err("Echte V17 Originalstations-Szene fehlt.".into());}
        let staged=world.resource_scope(|world,play:Mut<NativeSessionPlay>|world.resource_scope(|world,owner:Mut<ExtendedSessionOwner>|
            world.resource_scope(|world,mut scene:Mut<CombinedStationScene>|scene.stage_next_hidden(world,&play,&owner,target))))?;
        if !staged{return Ok(preliminary);}
        world.resource_scope(|world,mut scene:Mut<CombinedStationScene>|{
            let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();let read=owner.station_read(&play.bridge)?;
            scene.quote_next(world,play,&read,target)
        })
    }else{
        if !world.contains_resource::<NativeStationInspection>(){return Err("Echte Originalstations-Szene fehlt.".into());}
        let staged=world.resource_scope(|world,play:Mut<NativeSessionPlay>|world.resource_scope(|world,owner:Mut<ExtendedSessionOwner>|
            world.resource_scope(|world,mut inspection:Mut<NativeStationInspection>|inspection.stage_hidden_original(world,&play,&owner,target))))?;
        if !staged{return Ok(preliminary);}
        // Restore actual Play/owner for the same scene occupancy and mask proof.
        world.resource_scope(|world,mut inspection:Mut<NativeStationInspection>|{
            let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();let read=owner.station_read(&play.bridge)?;
            inspection.quote(world,play,Some(&read),target)
        })
    }
}
fn commit_purchase(play:&mut NativeSessionPlay,owner:&mut ExtendedSessionOwner,publication:rules::PreparedStationPublication<'_>,
    witness:rules::StationSiteWitness,target:StationStage)->Result<rules::StationPurchaseReceipt,String>{
    let intent={let read=owner.station_read_for_publication(&play.bridge,Some(&publication))?;
        StationPurchaseIntent::admit(owner.station_selection().ok_or("Originalstationsprofil fehlt")?,target,&read,witness)?};
    owner.purchase_local_station(&mut play.bridge,intent,publication)
}
fn confirm(world:&mut World,review:Review,target:StationStage,serial:u64,identity:replica::WorldIdentity)->Result<String,String>{
    let lang=local_language(world);
    let (shown,quote)=review.preview.ok_or("Originalstationsangebot noch nicht geprueft.")?;
    if review.world!=identity||review.target!=target||review.serial!=serial||!quote.physical_ready||quote.quote.status!=StationQuoteStatus::AwaitingSupportAndCheckpoint
        ||current_stamp(world,target)?!=shown||!local_ready(world){return Err("Originalstationsangebot nicht mehr aktuell; erneut pruefen.".into());}
    // Fresh actual same-frame physical witness; the old UI token cannot be
    // used as terrain, occupancy, ownership, price or payment proof.
    let (plan,frame)={let play=world.resource::<NativeSessionPlay>();
        (native_homebase::ready_plan(world,&play.bridge).cloned().ok_or("Aktueller Originalbasis-Nachweis fehlt")?,world.resource::<Pilot>().frame)};
    let combined=world.resource::<NativeSessionPlay>().bridge.role()==SessionRole::Host;
    let witness=if combined{
        world.resource_scope(|world,mut scene:Mut<CombinedStationScene>|{
            let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();let read=owner.station_read(&play.bridge)?;
            scene.current_purchase_witness(world,play,&read,target)
        })?
    }else{
        world.resource_scope(|world,mut inspection:Mut<NativeStationInspection>|{
            let play=world.resource::<NativeSessionPlay>();let owner=world.resource::<ExtendedSessionOwner>();let read=owner.station_read(&play.bridge)?;
            inspection.current_physical_witness(world,play,&read,target)
        })?
    };
    // Same exclusive current transaction. Never expose a hidden root or a
    // support until the actual canonical wallet has paid this exact wing.
    let receipt=world.resource_scope(|world,mut play:Mut<NativeSessionPlay>|world.resource_scope(|world,mut owner:Mut<ExtendedSessionOwner>|
        world.resource_scope(|world,mut view:Mut<WorldView>|{
            let receipt=if combined{
                world.resource_scope(|world,mut scene:Mut<CombinedStationScene>|{
                    let publication={let read=owner.station_read(&play.bridge)?;
                        scene.prepare_purchase_publication(world,&mut view,&plan,&read,&witness,target,frame)?};
                    commit_purchase(&mut play,&mut owner,publication,witness,target)
                })?
            }else{
                world.resource_scope(|world,mut inspection:Mut<NativeStationInspection>|{
                    let publication={let read=owner.station_read(&play.bridge)?;
                        inspection.prepare_publication_current(world,&mut view,&plan,&read,&witness,target,frame)?};
                    commit_purchase(&mut play,&mut owner,publication,witness,target)
                })?
            };
            // Actual paid original support/reveal is committed. Keep
            // movement/heat/save closed until new real propagation and
            // the actual bound peer support mirror confirm this stage.
            view.center=None;play.normal_foot_ready=None;play.normal_station_parked=None;
            play.object_scene_frame=None;play.object_stamp=None;
            Ok::<_,String>(receipt)
        })))?;
    if crate::native_station::qa::enabled(){
        let play=world.resource::<NativeSessionPlay>();
        if play.bridge.role()==SessionRole::Solo{
            if let Some(economy)=play.bridge.economy(){
                crate::native_station::qa::paid(receipt.world().profile,true,usize::from(wire(receipt.target())),receipt.order().seq,
                    receipt.euros(),f64::from_bits(shown.balance),economy.balance());
            }
        }
    }
    Ok(format!("{} {}: {} EUR. {}",name(receipt.target(),lang),lang.text("verbindlich gekauft","purchase confirmed"),lang.plain_decimal(receipt.euros(),2),lang.text("Originalmodell und Kontakte werden bestaetigt.","Confirming original model and contacts.")))
}
fn status_text(q:NativeStationQuote,lang:Language)->String{
    use StationQuoteStatus::*;
    let t=|de:&'static str,en:&'static str|lang.text(de,en);
    match q.quote.status{
        AuthorityUnavailable|ForeignSelection|InvalidTarget=>t("Originalstation nicht aktuell","Original station not current"),
        AlreadyOwned=>t("Bereits gebaut","Already built"),MissingWorkshop=>t("Werkstatt zuerst","Build workshop first"),
        MissingEngineering=>t("Engineering Rang 1 noetig","Engineering rank 1 required"),InsufficientFunds=>t("Zu wenig Guthaben","Insufficient funds"),
        AwaitingActualFrame=>t("Echte Spielrunde abwarten","Waiting for confirmed gameplay frame"),
        AwaitingBase=>t("Auf der freien Basis stehen","Stand on the clear base"),AwaitingAsset=>t("Originalmodell laedt","Loading original model"),
        AwaitingTerrainFit=>t("Originalfundament passt hier nicht","Original foundation does not fit here"),
        RetainedSnow=>t("Bauflaeche ganz freischmelzen","Thaw the entire footprint"),CheckingSnow=>t("Echte Schneeflaeche wird geprueft","Checking actual snow footprint"),
        Occupied=>t("Bauflaeche oder Basis belegt","Footprint or base occupied"),
        AwaitingSupportAndCheckpoint if q.physical_ready=>t("Bauplatz geprueft; Kauf bestaetigen","Site verified; confirm purchase"),
        AwaitingSupportAndCheckpoint=>t("Aktueller Stuetznachweis fehlt","Current support proof unavailable"),Ready=>t("Bestaetigte echte Transaktion","Actual transaction confirmed"),
    }.into()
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
pub(super) fn dispatch(world:&mut World,pending:Option<(replica::WorldIdentity,Command)>,other_command:bool)->bool{
    if !world.contains_resource::<NativeStationUi>(){return false;}
    let lang=local_language(world);
    let allowed=world.get_resource::<ExtendedSessionOwner>().is_some_and(|o|o.station_selection().is_some()&&!o.station_activation_pending())
        &&world.get_resource::<NativeSessionPlay>().is_some_and(|p|!p.bridge.station_solo_pending())
        &&world.get_resource::<cozy_menu::FieldState>().is_some_and(|p|!p.is_hidden()&&p.page==cozy_menu::Page::Industry);
    if !allowed||other_command{clear(world);if pending.is_some(){notice(world,Err(lang.text("Originalstation nicht aktuell verfuegbar.","Original station not currently available.").into()),false);}return false;}
    world.resource_scope(|world,mut ui:Mut<NativeStationUi>|{
        if let Some((identity,command))=pending{
            match command{
                Command::QuoteStation{target}=>{
                    let result=(||->Result<(),String>{let target=stage(target).ok_or("Unbekannte Originalstationsstufe")?;
                        let actual=current_stamp(world,target)?;
                        if actual.world!=identity||next(actual.current)!=Some(target){return Err("Veraltete Originalstationsauswahl.".into());}
                        ui.next_review=ui.next_review.checked_add(1).ok_or("Originalstations-Angebotsgrenze erreicht")?;
                        ui.review=Some(Review{world:identity,target,serial:ui.next_review,preview:None});Ok(())})();
                    if let Err(e)=result{ui.clear();notice(world,Err(e),false);return false;}
                    notice(world,Ok(lang.text("Originalbauplatz wird geprueft. Erst ein eigener bestaetigter Klick kann kaufen.","Checking original construction site. Only a separate confirmation can purchase.").into()),false);
                },
                Command::ConfirmStation{target,review}=>{
                    let result=ui.review.take().ok_or("Kein aktuelles Originalstationsangebot.".to_owned()).and_then(|current|
                        confirm(world,current,stage(target).ok_or("Unbekannte Originalstationsstufe")?,review,identity));
                    let paid=result.is_ok();notice(world,result,true);return paid;
                },_=>return false,
            }
        }
        if let Err(e)=update_review(world,&mut ui){ui.clear();notice(world,Err(e),false);}
        false
    })
}
/// Same existing menu resource. Actual canonical paid stage and exact frozen
/// price; a physically reviewed UI option is only an invitation to recheck.
pub(super) fn options(world:&World)->Option<(String,Vec<ForestIndustryOption>)>{
    let lang=local_language(world);
    let play=world.get_resource::<NativeSessionPlay>()?;let owner=world.get_resource::<ExtendedSessionOwner>()?;
    let selection=owner.station_selection()?;let paid=owner.station_read(&play.bridge).ok()?.paid_stage();
    let summary=format!("Station: {} | {} EUR\n{}\n{}",name(paid,lang),lang.plain_decimal(play.bridge.economy()?.balance(),2),lang.text("Auf der Originalbasis kaufen.","Purchase at the original base."),lang.text("Werkstatt/Hangar: echte Bauflaechen.","Workshop/hangar: actual footprints."));
    let Some(target)=next(paid) else{return Some((summary,Vec::new()));};let stamp=current_stamp(world,target).ok();
    let preliminary=prelim(world,target).ok()?;let requested=world.get_resource::<NativeStationUi>()?.review.filter(|r|r.world==owner.world_identity()&&r.target==target);
    let current=requested.and_then(|r|r.preview.filter(|(shown,_)|Some(*shown)==stamp).map(|(_,q)|(r,q)));
    let shown=current.map_or(preliminary,|(_,q)|q);
    let confirm=current.filter(|(_,q)|q.physical_ready&&q.quote.status==StationQuoteStatus::AwaitingSupportAndCheckpoint);
    let pending=world.get_resource::<IndustryInput>().is_some_and(|i|i.pending.is_some());
    let enabled=!pending&&stamp.is_some()&&(confirm.is_some()||matches!(preliminary.quote.status,StationQuoteStatus::AwaitingActualFrame|StationQuoteStatus::AwaitingAsset));
    let connected=play.bridge.role()==SessionRole::Host&&(play.bridge.host_industry_topology_locked()||play.bridge.host_industry_topology_binding().is_some());
    let price=selection.price(target)?;
    let price_label=lang.plain_decimal(price,2);
    let detail=match shown.checked_tiles{Some((done,total))=>format!("{price_label} EUR | {done}/{total} {}",lang.text("Schneefelder","snow tiles")),None=>format!("{price_label} EUR | {}",lang.text("Originale Erweiterung","Original extension"))};
    let command=confirm.map_or(Command::QuoteStation{target:wire(target)},|(r,_)|Command::ConfirmStation{target:wire(target),review:r.serial});
    let title=if lang==Language::De{format!("{} bauen",name(target,lang))}else{format!("Build {}",name(target,lang))};
    Some((summary,vec![ForestIndustryOption{title,detail,availability:if connected{lang.text("Nur ohne verbundenen Mitspieler bauen","Build only with no connected peer").into()}else{status_text(shown,lang)},enabled,command}]))
}
