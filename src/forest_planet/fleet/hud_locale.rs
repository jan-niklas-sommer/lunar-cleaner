//! E265 localised presentation of the existing actual Fleet HUD. No input,
//! service, movement, quote, economy or vehicle-model ownership lives here.
//! Legacy/default German instruments retain their existing render contract.
use super::*;
use crate::locale::Language;
use crate::global_progress_stats::Eta;

fn num(value:f64,places:usize)->String {Language::En.plain_decimal(value,places)}
pub(super) fn model_name(t:&VehicleProfile,lang:Language)->String{lang.equipment_name(&t.id,&t.name)}
fn device(t:&VehicleProfile,lang:Language)->String{
    if lang==Language::De{return t.device.clone();}
    // These are actual stable vehicle kinds and heating capability, not a
    // string comparison against arbitrary canonical profile labels.
    if !t.can_heat(){return "Transport".into();}
    match t.id.as_str(){"unimog"=>"Steam bell".into(),"hovercraft"=>"Twin blower".into(),"ufo"=>"Vertical heat beam".into(),_=>t.device.clone()}
}
fn mode(value:Mode)->&'static str{match value{Mode::Off=>"Off",Mode::Auto=>"Auto",Mode::Manual=>"Manual"}}
fn service(value:FieldService)->&'static str{match value{
    FieldService::Ready=>"Field service ready",FieldService::Unavailable=>"Vehicles unavailable",
    FieldService::Loading=>"Loading service site",FieldService::NoHomeRoad=>"No confirmed base road",
    FieldService::Outside=>"Return to base",FieldService::Wet=>"Dry ground only",FieldService::Blocked=>"Service site blocked",
    FieldService::Airborne=>"Land first",FieldService::Moving=>"Stop first",FieldService::NoPad=>"No free pad for this tier",
    FieldService::Full=>"Battery full",FieldService::Funds=>"Insufficient funds",
}}
fn key(f:&Fleet,kb:&'static str,pad:&'static str)->&'static str{if f.gamepad{pad}else{kb}}
fn camera(f:&Fleet)->&'static str{if f.cockpit{"External view"}else{"Cockpit"}}
pub(super) fn wallet(play:&authority::Presentation<'_>)->String{
    if play.economy.sandbox(){"Free play".into()}else{format!("{} €",num(play.economy.balance(),2))}
}
/// Static geometry keeps the exact existing rows. The selected language can
/// update their actual authored values live, without spawning another HUD.
pub(super) fn static_value(k:&Label,f:&Fleet,lang:Language)->Option<String>{
    let t=|de:&'static str,en:&'static str|lang.text(de,en);
    Some(match k{
        Label::GarageTitle=>if f.unified{t("Feldservice","Field service").into()}else{t("Fahrzeughalle","Vehicle hall").into()},
        Label::GarageHeader(n)=>match *n{
            0=>t("STUFE   /   FAHRZEUG","TIER   /   VEHICLE"),1=>t("SPUR","WIDTH"),2=>t("MAX. FLÄCHE","MAX. AREA"),
            3=>t("PREIS","PRICE"),4 if f.unified=>t("BESITZ","OWNERSHIP"),4=>t("GARAGE","GARAGE"),_=>return None,
        }.into(),
        Label::TierName(i)=>model_name(f.profiles.tiers.get(*i)?,lang),
        Label::TierDevice(i)=>device(f.profiles.tiers.get(*i)?,lang),
        Label::TierWidth(i)=>{let tier=f.profiles.tiers.get(*i)?;if tier.can_heat(){format!("{} m",lang.plain_decimal(tier.width_m,1))}else{"-".into()}},
        Label::TierArea(i)=>format!("{} m²/s",lang.plain_decimal(f.profiles.tiers.get(*i)?.area_m2_s(),0)),
        Label::TierPrice(i)=>format!("{} €",lang.plain_decimal(f.profiles.tiers.get(*i)?.price,2)),
        _=>return None,
    })
}
/// The same actual local conditions as the historical notice. Free-form
/// owner/vehicle diagnostics remain exact and are not guessed or rewritten.
pub(super) fn notice(f:&Fleet,play:&authority::Presentation<'_>,pilot:&Pilot,ready:bool)->String{
    if play.fatal_visual{return play.status.to_owned();}
    if !ready{return "Loading forest and snow cover …".into();}
    if f.recall>0.{return format!("Returning to base · {} %",num(100.*f.recall/f.profiles.station_recall_s,0));}
    if !f.msg.is_empty(){return f.msg.clone();}
    if !pilot.captured&&!f.menu{return key(f,"Click in the game to continue","Move the left stick to continue").into();}
    if f.driven&&!f.menu{
        let p=&f.profiles.tiers[f.index.unwrap_or(f.choice)];
        if p.can_heat()&&f.altitude>p.work_altitude_m&&f.work.mode!=Mode::Off{
            return format!("Descend to at most {} m to heat",num(p.work_altitude_m,1));}
    }else if !f.menu{return play.status.to_owned();}
    String::new()
}
pub(super) fn price_eta(value:Eta)->String{match value{
    Eta::Complete=>"Price covered".into(),Eta::Estimate{seconds} if seconds.is_finite()&&seconds>=0.=>
        if seconds<60.{format!("Price ~{} s",num(seconds,0))}else{format!("Price ~{} min",num(seconds/60.,1))},
    Eta::Waiting=>"Price ETA: measuring".into(),Eta::Stopped=>"Price ETA: idle".into(),
    Eta::Unstable=>"Price ETA: unstable".into(),_=>"Price ETA unavailable".into(),
}}
/// English labels for the actual same confirmed frame. Only presentation
/// branches are translated. Existing availability, choice, distances, rates,
/// physics, active controls and financial terms are supplied, not recreated.
pub(super) fn value(k:&Label,f:&Fleet,play:&authority::Presentation<'_>,availability:Option<&FleetAvailability>,
    eta:Option<&str>,fraction:f64,msg:&str,choice_name:&str,wallet:&str)->String{
    let i=f.index.unwrap_or(f.choice);let t=&f.profiles.tiers[i];let choice=&f.profiles.tiers[f.choice];
    let lang=Language::En;
    let energy_free=f.profiles.energy_free_players();
    let flight=f.driven&&f.arcade_aircraft(i);
    match k{
        Label::Wallet=>wallet.to_owned(),
        Label::Area if f.driven&&i==PLANE=>format!("{} m flown",num(f.travel,0)),
        Label::Area if f.driven&&!t.can_heat()=>format!("{} m driven",num(f.travel,0)),
        Label::Area=>format!("{} m² snow-free",num(play.economy.area(),1)),
        Label::Account=>format!("Balance     {wallet}"),Label::Speed=>num(f.speed.abs()*3.6,0),
        Label::Name=>format!("{} · {}",model_name(t,lang),if f.charging{"Charging"}else if t.can_heat(){mode(f.work.mode)}else{"Travel"}),
        Label::Meter if flight=>format!("Throttle {} % | {} m",num(100.*f.aircraft.map_or(0.,|s|s.throttle),0),num(f.altitude,1)),
        Label::Meter if energy_free && !t.can_heat()=>format!("{} m distance",num(f.travel,0)),
        Label::Meter if energy_free=>format!("Actual {} m²/s",num(if f.work.active{f.rate}else{0.},1)),
        Label::Meter if !t.can_heat()=>format!("Battery {} %   ·   {} kWh",num(100.*fraction,0),num(f.garage.battery[i],1)),
        Label::Meter=>format!("Battery {} %   ·   Actual {} m²/s",num(100.*fraction,0),num(if f.work.active{f.rate}else{0.},1)),
        Label::Message=>msg.into(),
        Label::Status(j) if availability.is_some()=>{let row=availability.unwrap().tiers[*j];match row.ownership{
            TierAvailability::Owned if f.driven&&f.index==Some(*j)=>"In use".into(),
            TierAvailability::Owned if energy_free=>"Owned".into(),
            TierAvailability::Owned=>format!("Owned / {}%",num(100.*(row.battery_kwh/row.capacity_kwh).clamp(0.,1.),0)),
            TierAvailability::Buy=>"Available".into(),TierAvailability::Predecessor=>"Locked".into(),
            TierAvailability::Funds=>"Insufficient funds".into(),TierAvailability::Unavailable=>"Unavailable".into(),}},
        Label::Status(j)=>if f.driven&&f.index==Some(*j){"In use"}else if f.garage.owned[*j]{"Ready"}else if *j>0&&!f.garage.owned[*j-1]{"Locked"}else{"For sale"}.into(),
        Label::Selection if !msg.is_empty()=>msg.into(),
        Label::Selection if availability.is_some()=>{
            let a=availability.unwrap();let row=a.tiers[a.selected];
            let authored=match a.authored{AuthoredGarageAvailability::NoRegisteredStation=>"No built garage"};
            let access=if a.selected_pad!=FieldService::Ready{service(a.selected_pad)}else{match row.ownership{
                TierAvailability::Predecessor=>"Previous tier required",TierAvailability::Funds=>"Insufficient funds",
                TierAvailability::Unavailable=>"Vehicles inactive",_=>"Field service ready"}};
            if row.ownership==TierAvailability::Owned&&energy_free{format!("{choice_name} | Owned | {access} | {authored}")}
            else if row.ownership==TierAvailability::Owned{format!("{choice_name} | Battery {}/{} kWh | {access} | {authored}",num(row.battery_kwh,1),num(row.capacity_kwh,1))}
            else{format!("{choice_name} | {} EUR | {access} | {authored}",num(row.price,2))}
        },
        Label::Selection if energy_free&&!choice.can_heat()=>format!("{choice_name} · Transport only · Top speed {} km/h",num(choice.travel_speed_m_s*3.6,0)),
        Label::Selection if energy_free=>format!("{choice_name} · Work speed {} km/h · Max {} m²/s",num(choice.work_speed_m_s*3.6,0),num(choice.area_m2_s(),1)),
        Label::Selection if !choice.can_heat()=>format!("{choice_name} · Transport only · Top speed {} km/h · Battery {} kWh",num(choice.travel_speed_m_s*3.6,0),num(f.research_machine.capacity_kwh(choice),1)),
        Label::Selection=>format!("{choice_name} · Work speed {} km/h · Battery {} kWh · Heat {} kW",num(choice.work_speed_m_s*3.6,0),num(f.research_machine.capacity_kwh(choice),1),num(choice.heat_kw,0)),
        Label::Comparison=>{
            let operation=if choice.can_heat(){format!("Work {} km/h",num(choice.work_speed_m_s*3.6,0))}else{"Transport only".into()};
            let demand=f.research_machine.energy_kwh(choice,3600.,true,choice.can_heat());let capacity=f.research_machine.capacity_kwh(choice);
            let mut detail=if energy_free{format!("Travel {} km/h | {operation} | Max {} m²/s",num(choice.travel_speed_m_s*3.6,0),num(choice.area_m2_s(),1))}
            else{format!("Travel {} km/h | {operation} | Battery {} kWh | Full load {} kW | {} €/kWh",
                num(choice.travel_speed_m_s*3.6,0),num(capacity,1),num(demand,1),num(choice.price_per_kwh,2))};
            if let Some(eta)=eta{detail.push_str(" | ");detail.push_str(eta);}detail
        },
        Label::Action if availability.is_some()=>{
            let a=availability.unwrap();let row=a.tiers[a.selected];
            let action=if a.selected_pad!=FieldService::Ready{service(a.selected_pad)}else{match row.ownership{
                TierAvailability::Owned=>"board",TierAvailability::Buy=>"buy & board",TierAvailability::Predecessor=>"Previous tier required",
                TierAvailability::Funds=>"Insufficient funds",TierAvailability::Unavailable=>"Unavailable"}};
            if a.selected_pad==FieldService::Ready&&matches!(row.ownership,TierAvailability::Owned|TierAvailability::Buy){
                format!("{} select     {} {action}     {} close",key(f,"1-5 / arrows","D-pad"),key(f,"Enter","A"),key(f,"Esc","B"))}
            else{format!("{} select      {action}      {} close",key(f,"1-5 / arrows","D-pad"),key(f,"Esc","B"))}
        },
        Label::Action=>format!("{} select     {} {}     {} close",key(f,"1–5 or arrows","D-pad"),key(f,"Enter","A"),
            if f.garage.owned[f.choice]{"board"}else{"buy and board"},key(f,"Esc","B")),
        Label::Guide if !f.driven=>format!("{} · {} garage · {} board · hold {} to return",lang.equipment_name(&play.economy.selected().id,&play.economy.selected().name),key(f,"G","Start"),key(f,"F","X"),key(f,"R","Select")),
        Label::Keys if !f.driven=>key(f,"WASD walk · Left mouse heat · B tools · Esc release mouse","Start opens vehicle hall · D-pad select · A board").into(),
        Label::Guide if flight=>{
            let state=if !f.airborne_aircraft(){"Ground / taxi"}else if f.profiles.cessna_flight().is_some_and(|c|f.speed<c.stall_speed_m_s){"WARNING: stall"}else{"Cruise"};
            format!("Transport flight | {state} | {} {}",key(f,"V","D-pad right"),camera(f))
        },
        Label::Keys if flight=>key(f,
            "W/S throttle  |  A/D turn  |  Shift/Ctrl pitch  |  F ground only  |  hold R to base",
            "L-stick throttle/turn  |  RB/LB pitch  |  X ground only  |  hold Select to base").into(),
        Label::Guide if i==PLANE=>format!("Transport flight · {} m altitude · {} altitude · {} {}",num(f.altitude,1),key(f,"Space/Ctrl","RB/LB"),key(f,"V","D-pad right"),camera(f)),
        Label::Keys if i==PLANE&&energy_free=>key(f,"WASD fly · F leave · G garage · hold R to base","L-stick fly · X leave · Start garage · Select return").into(),
        Label::Keys if i==PLANE=>key(f,"WASD fly · F leave · L charge · G garage · hold R to base","L-stick fly · X leave · D-pad Up charge · Start garage · Select return").into(),
        Label::Guide if !t.can_heat()=>format!("Transport only · {} drive · {} {} · {} leave",key(f,"WASD","L-stick"),key(f,"V","D-pad right"),camera(f),key(f,"F","X")),
        Label::Keys if !t.can_heat()&&energy_free=>key(f,"C reset view · G garage · hold R to base","L3 reset view · Start garage · hold Select to base").into(),
        Label::Keys if !t.can_heat()=>key(f,"C reset view · L charge · G garage · hold R to base","L3 reset view · D-pad Up charge · Start garage · hold Select to base").into(),
        Label::Guide=>{
            let action=match (f.work.mode,i==UFO){
                (Mode::Off,_)=>key(f,"M start auto","Y start auto"),
                (Mode::Auto,false) if f.work.tracker.building=>key(f,"House in focus · M manual","House in focus · Y manual"),
                (Mode::Auto,false) if f.work.tracker.site.is_some()=>key(f,"Tree in focus · M manual","Tree in focus · Y manual"),
                (Mode::Auto,false) if f.work.tracker.sweeping=>key(f,"Scanning around · M manual","Scanning around · Y manual"),
                (Mode::Auto,_)=>key(f,"M to manual","Y to manual"),
                (Mode::Manual,true)=>key(f,"Hold left mouse to heat","Hold RT to heat"),
                (Mode::Manual,false)=>key(f,"Mouse 360° · left heat","R-stick 360° · RT heat"),
            };
            let altitude=if t.climb_m_s>0.{format!(" · {} m altitude",num(f.altitude,1))}else{String::new()};let prefix=if t.front_lead_m>0.{"Front + "}else{""};
            format!("{prefix}{} · {action} · {} off{altitude}",device(t,lang),key(f,"X","D-pad down"))
        },
        Label::Keys if f.manual_roof()=>key(f,"WASD drive · C forward · V aim view · M mode · F leave · G garage","L-stick drive · L3 forward · D-pad right view · Y mode · X leave").into(),
        Label::Keys=>{let climb=if t.climb_m_s>0.{key(f," · Space/Ctrl altitude"," · RB/LB altitude")}else{""};
            let charge=if energy_free{""}else{key(f," · L charge"," · D-pad up charge")};
            format!("{}{} · {} view{} · {} leave · {} garage · {} return",key(f,"WASD","L-stick"),climb,key(f,"V","D-pad right"),charge,key(f,"F","X"),key(f,"G","Start"),key(f,"R","Select"))},
        // Static labels are independently handled by the same existing rows.
        _=>String::new(),
    }
}
