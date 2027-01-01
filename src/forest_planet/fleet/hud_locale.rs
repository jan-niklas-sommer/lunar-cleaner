//! E265 localised presentation of the existing actual Fleet HUD. No input,
//! service, movement, quote, economy or vehicle-model ownership lives here.
//! Legacy/default German instruments retain their existing render contract.
use super::*;
use crate::locale::Language;
use crate::control_settings::{BindingDevice,InputMethod,keyboard_label};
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

/// No shadow settings or remembered labels: read the actual same immutable
/// controls as control_authority. Auto follows its last actual device (pad
/// wins simultaneous input); explicit methods override a stale last device.
pub(super) struct MappedHints<'a>{
    settings:&'a ControlSettings,
    device:BindingDevice,
    lang:Language,
}
impl<'a> MappedHints<'a>{
    pub(super) fn current(legacy:bool,settings:Option<&'a ControlSettings>,last_pad:bool,lang:Language)->Option<Self>{
        if legacy{return None;}
        let settings=settings?;
        let device=match settings.input_method(){
            InputMethod::KeyboardMouse=>BindingDevice::KeyboardMouse,
            InputMethod::Gamepad=>BindingDevice::Gamepad,
            InputMethod::Auto=>if last_pad{BindingDevice::Gamepad}else{BindingDevice::KeyboardMouse},
        };
        Some(Self{settings,device,lang})
    }
    fn t(&self,de:&'static str,en:&'static str)->&'static str{self.lang.text(de,en)}
    fn label(&self,a:A)->String{
        let label=if self.lang==Language::En{self.settings.label_en(a,self.device)}else{self.settings.label(a,self.device)};
        // Only compact the separator of the canonical display labels, never
        // guess controller families, scan codes or a binding from a caption.
        label.replace(" / ","/")
    }
    fn pair(&self,a:A,b:A)->String{format!("{}/{}",self.label(a),self.label(b))}
    fn move_axes(&self)->String{
        if self.device==BindingDevice::Gamepad{
            // The input owner reads sticks(settings), including Swap Sticks.
            self.label(A::FleetForward)
        }else{format!("{}/{}",self.pair(A::FleetForward,A::FleetBackward),self.pair(A::FleetLeft,A::FleetRight))}
    }
    fn look(&self)->String{
        if self.device==BindingDevice::Gamepad{self.label(A::FleetAimLeft)}
        else{self.t("Maus","Mouse").into()}
    }
    fn pitch(&self,f:&Fleet,i:usize)->String{
        // Same exact context switch as Fleet::control_authority: road air
        // pitch and the arcade aircraft are not the ordinary height axes.
        let (up,down)=if f.arcade_aircraft(i)||f.unified&&f.profiles.road_suspension(i).is_some(){
            (A::FlightClimb,A::FlightDescend)
        }else{(A::FleetClimb,A::FleetDescend)};
        self.pair(up,down)
    }
    fn menu_label(&self,a:A,f:&Fleet)->String{
        // control_authority processes MenuBack first, then FleetGarage and
        // direct slot selection, before it processes menu movement/activate.
        // Menu/Fleet cross-context overlaps are allowed. A single safely
        // usable keyboard alternative must survive an overlap of the other.
        if a==A::MenuBack{return self.label(a);}
        let shadowed=|has: &dyn Fn(A)->bool|has(A::FleetGarage)||!f.seat_switch_blocked()&&
            [A::FleetSlot1,A::FleetSlot2,A::FleetSlot3,A::FleetSlot4,A::FleetSlot5].into_iter().any(has);
        let conflict=||self.t("Tastenkonflikt","Binding conflict").to_owned();
        match self.device{
            BindingDevice::KeyboardMouse=>{
                let keys=self.settings.keys(a);
                if keys.is_empty(){return self.label(a);}
                let usable=keys.iter().copied().filter(|key|!shadowed(&|earlier|self.settings.keys(earlier).contains(key)))
                    .map(|key|keyboard_label(key,self.lang==Language::En)).collect::<Vec<_>>();
                if usable.is_empty(){conflict()}else{usable.join("/")}
            }
            BindingDevice::Gamepad=>{
                if self.settings.pad_button(a).is_some_and(|button|shadowed(&|earlier|self.settings.pad_button(earlier)==Some(button))){
                    conflict()
                }else{self.label(a)}
            }
        }
    }
}
/// Exact existing owner notices which carried physical default keys. Keep the
/// actual readiness, error and recall precedence; do not rewrite arbitrary
/// diagnostics by replacing single letters or words like "Strg".
pub(super) fn mapped_notice(f:&Fleet,play:&authority::Presentation<'_>,pilot:&Pilot,ready:bool,h:&MappedHints<'_>)->Option<String>{
    if play.fatal_visual||!ready||f.recall>0.{return None;}
    if !f.msg.is_empty(){
        let recall=||h.label(A::FleetRecall);
        return Some(match f.msg.as_str(){
            "Zum Fahrzeugwechsel an die Basis - R halten"=>format!("{} · {} {}",h.t("Zum Fahrzeugwechsel an die Basis","Return to base to switch vehicles"),recall(),h.t("halten","hold")),
            // The same old error also arises for airborne road vehicles.
            // Pitch-down is not a guaranteed landing control in that mode.
            "Erst mit Strg landen • R zur Basis"=>format!("{} · {} {}",h.t("Erst landen","Land first"),recall(),h.t("zur Basis halten","hold to return")),
            "Ausgang versperrt • R für Rückholung halten"=>format!("{} · {} {}",h.t("Ausgang versperrt","Exit blocked"),recall(),h.t("zur Rückholung halten","hold to recall")),
            "Laden an der Basis • R halten"=>format!("{} · {} {}",h.t("Laden an der Basis","Charge at base"),recall(),h.t("halten","hold")),
            "Akku leer • R zur Basis halten, dann L zum Laden"=>format!("{} · {} {}, {} {}",h.t("Akku leer","Battery empty"),recall(),h.t("zur Basis halten","hold to return"),h.label(A::FleetCharge),h.t("laden","charge")),
            _=>f.msg.clone(),
        });
    }
    if !pilot.captured&&!f.menu{
        // Exactly the forward keyboard edge or actual movement stick that
        // the Fleet controller accepts to re-capture; not a hardcoded click.
        return Some(format!("{} · {}",h.label(A::FleetForward),h.t("zum Fortfahren","to continue")));
    }
    None
}
/// Only interactive labels have a mapped counterpart. Their actual state,
/// availability and text continue to be rendered in the same HUD cards.
pub(super) fn mapped_value(k:&Label,f:&Fleet,play:&authority::Presentation<'_>,availability:Option<&FleetAvailability>,
    h:&MappedHints<'_>)->Option<String>{
    if !matches!(k,Label::Action|Label::Guide|Label::Keys){return None;}
    let lang=h.lang;
    let i=f.index.unwrap_or(f.choice);
    let vehicle=&f.profiles.tiers[i];
    let energy_free=f.profiles.energy_free_players();
    let flight=f.driven&&f.arcade_aircraft(i);
    let t=|de,en|h.t(de,en);
    let key=|a|h.label(a);
    let board=||key(A::FleetBoard);
    let garage=||key(A::FleetGarage);
    let recall=||key(A::FleetRecall);
    let view=||key(A::FleetView);
    let camera=||if f.cockpit{t("Außenansicht","External view")}else{"Cockpit"};
    let return_hint=||format!("{} {}",recall(),t("zur Basis halten","hold to return"));
    let movement=||h.move_axes();
    let pitch=||h.pitch(f,i);
    let charge=||if energy_free{String::new()}else{format!(" · {} {}",key(A::FleetCharge),t("laden","charge"))};
    Some(match k{
        Label::Action=>{
            let selection=format!("{}/{} {}",h.menu_label(A::MenuUp,f),h.menu_label(A::MenuDown,f),t("wählen","select"));
            let close=format!("{} {}",h.menu_label(A::MenuBack,f),t("schließen","close"));
            // Direct slot shortcuts are optional; show the ordinary actual
            // selection path rather than imply unbound/overlapping 1–5.
            let (action,available)=if let Some(a)=availability{
                let row=a.tiers[a.selected];
                let text=if a.selected_pad!=FieldService::Ready{
                    if lang==Language::En{service(a.selected_pad)}else{a.selected_pad.label()}
                }else{match row.ownership{
                    TierAvailability::Owned=>t("einsteigen","board"),TierAvailability::Buy=>t("kaufen & einsteigen","buy & board"),
                    TierAvailability::Predecessor=>t("Vorstufe fehlt","Previous tier required"),
                    TierAvailability::Funds=>t("Zu wenig Geld","Insufficient funds"),
                    TierAvailability::Unavailable=>t("Nicht aktiv","Unavailable"),
                }};
                (text,a.selected_pad==FieldService::Ready&&matches!(row.ownership,TierAvailability::Owned|TierAvailability::Buy))
            }else{(if f.garage.owned[f.choice]{t("einsteigen","board")}else{t("kaufen und einsteigen","buy and board")},true)};
            if available{format!("{selection} · {} {action} · {close}",h.menu_label(A::MenuActivate,f))}
            else{format!("{selection} · {action} · {close}")}
        },
        Label::Guide if !f.driven=>format!("{} · {} {} · {} {} · {}",lang.equipment_name(&play.economy.selected().id,&play.economy.selected().name),
            garage(),t("Garage","garage"),board(),t("einsteigen","board"),return_hint()),
        Label::Keys if !f.driven=>format!("{} {} · {} {}",garage(),t("Garage","garage"),board(),t("Fahrzeug","vehicle")),
        Label::Guide if flight=>{
            let state=if !f.airborne_aircraft(){t("Boden / Anrollen","Ground / taxi")}
            else if f.profiles.cessna_flight().is_some_and(|c|f.speed<c.stall_speed_m_s){t("WARNUNG: Strömungsabriss","WARNING: stall")}
            else{t("Reiseflug","Cruise")};
            format!("{} | {state} | {} {}",t("Transportflug","Transport flight"),view(),camera())
        },
        Label::Keys if flight=>format!("{} {} · {} {} · {} {} · {}",movement(),t("Gas/Kurve","throttle/turn"),
            pitch(),t("Nase","pitch"),board(),t("nur am Boden","ground only"),return_hint()),
        Label::Guide if i==PLANE=>format!("{} · {} m · {} {} · {} {}",t("Transportflug","Transport flight"),
            lang.plain_decimal(f.altitude,1),pitch(),t("Höhe","altitude"),view(),camera()),
        Label::Keys if i==PLANE=>format!("{} {} · {} {}{} · {} {} · {}",movement(),t("fliegen","fly"),board(),
            t("aussteigen","leave"),charge(),garage(),t("Garage","garage"),return_hint()),
        Label::Guide if !vehicle.can_heat()=>format!("{} · {} {} · {} {} · {} {}",t("Nur Transport","Transport only"),
            movement(),t("fahren","drive"),view(),camera(),board(),t("aussteigen","leave")),
        Label::Keys if !vehicle.can_heat()=>{
            let road_pitch=if f.unified&&f.profiles.road_suspension(i).is_some(){format!(" · {} {}",pitch(),t("Luftneigung","air pitch"))}else{String::new()};
            format!("{} {}{} · {} {} · {}{road_pitch}",key(A::FleetRecenter),t("Blick zentrieren","reset view"),charge(),
                garage(),t("Garage","garage"),return_hint())
        },
        Label::Guide=>{
            let action=match (f.work.mode,i==UFO){
                (Mode::Off,_)=>format!("{} {}",key(A::FleetHeatMode),t("Automatik starten","start auto")),
                (Mode::Auto,false) if f.work.tracker.building=>format!("{} · {} {}",t("Haus im Fokus","House in focus"),key(A::FleetHeatMode),t("manuell","manual")),
                (Mode::Auto,false) if f.work.tracker.site.is_some()=>format!("{} · {} {}",t("Baum im Fokus","Tree in focus"),key(A::FleetHeatMode),t("manuell","manual")),
                (Mode::Auto,false) if f.work.tracker.sweeping=>format!("{} · {} {}",t("Rundumsuche","Scanning around"),key(A::FleetHeatMode),t("manuell","manual")),
                (Mode::Auto,_)=>format!("{} {}",key(A::FleetHeatMode),t("zu Manuell","to manual")),
                (Mode::Manual,true)=>format!("{} {}",key(A::FleetHeat),t("halten zum Heizen","hold to heat")),
                (Mode::Manual,false)=>format!("{} 360° · {} {}",h.look(),key(A::FleetHeat),t("heizen","heat")),
            };
            let altitude=if vehicle.climb_m_s>0.{format!(" · {} m {}",lang.plain_decimal(f.altitude,1),t("Höhe","altitude"))}else{String::new()};
            let prefix=if vehicle.front_lead_m>0.{"Front + "}else{""};
            format!("{prefix}{} · {action} · {} {}{altitude}",device(vehicle,lang),key(A::FleetHeatOff),t("aus","off"))
        },
        Label::Keys if f.manual_roof()=>format!("{} {} · {} {} · {} {} · {} {} · {} {} · {} {}",movement(),t("fahren","drive"),
            key(A::FleetRecenter),t("nach vorn","forward"),view(),t("Zieloptik","aim view"),key(A::FleetHeatMode),t("Modus","mode"),
            board(),t("aussteigen","leave"),garage(),t("Garage","garage")),
        Label::Keys=>{
            let climb=if vehicle.climb_m_s>0.{format!(" · {} {}",pitch(),t("Höhe","altitude"))}
                else if f.unified&&f.profiles.road_suspension(i).is_some(){format!(" · {} {}",pitch(),t("Luftneigung","air pitch"))}
                else{String::new()};
            format!("{}{} · {} {}{} · {} {} · {} {} · {}",movement(),climb,view(),t("Sicht","view"),charge(),
                board(),t("aussteigen","leave"),garage(),t("Garage","garage"),return_hint())
        },
        _=>return None,
    })
}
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

#[cfg(test)]
mod mapped_hint_regressions{
    use super::*;
    use crate::control_settings::{CaptureOutcome,ControlCommand};
    fn rebind(settings:&mut ControlSettings,action:A,key:KeyCode){
        let mut keys=ButtonInput::default();
        let mouse=ButtonInput::default();
        settings.apply(ControlCommand::BeginCapture{action,device:BindingDevice::KeyboardMouse}).unwrap();
        assert_eq!(settings.observe_capture(&keys,&mouse,None,true),CaptureOutcome::Waiting);
        keys.press(key);
        assert_eq!(settings.observe_capture(&keys,&mouse,None,true),CaptureOutcome::Applied);
        assert!(settings.just_pressed(action,&keys,&mouse));
        keys.release(key);keys.clear();
        settings.observe_capture(&keys,&mouse,None,true);
        settings.observe_capture(&keys,&mouse,None,true);
        assert!(!settings.blocked());
    }
    fn rebind_pad(settings:&mut ControlSettings,action:A,button:GamepadButton){
        let keys=ButtonInput::default();
        let mouse=ButtonInput::default();
        let mut pad=Gamepad::default();
        settings.apply(ControlCommand::BeginCapture{action,device:BindingDevice::Gamepad}).unwrap();
        assert_eq!(settings.observe_capture(&keys,&mouse,Some(&pad),true),CaptureOutcome::Waiting);
        pad.digital_mut().press(button);
        assert_eq!(settings.observe_capture(&keys,&mouse,Some(&pad),true),CaptureOutcome::Applied);
        assert!(settings.pad_just_pressed(action,&pad));
        pad.digital_mut().release(button);pad.digital_mut().clear();
        settings.observe_capture(&keys,&mouse,Some(&pad),true);
        settings.observe_capture(&keys,&mouse,Some(&pad),true);
        assert!(!settings.blocked());
    }
    #[test]
    fn current_device_and_exact_rebind_replace_legacy_hints(){
        let mut settings=ControlSettings::default();
        assert!(MappedHints::current(true,Some(&settings),false,Language::De).is_none());
        assert!(MappedHints::current(false,None,true,Language::En).is_none());
        let h=MappedHints::current(false,Some(&settings),false,Language::En).unwrap();
        assert_eq!(h.move_axes(),"W/S/A/D");
        assert_eq!(h.label(A::FleetBoard),"F");
        rebind(&mut settings,A::FleetBoard,KeyCode::F12);
        rebind(&mut settings,A::FleetForward,KeyCode::KeyI);
        let h=MappedHints::current(false,Some(&settings),false,Language::De).unwrap();
        assert_eq!(h.label(A::FleetBoard),"F12");
        assert_eq!(h.move_axes(),"I/S/A/D");
        let h=MappedHints::current(false,Some(&settings),true,Language::En).unwrap();
        assert_eq!(h.label(A::FleetBoard),"X/Square");
        assert_eq!(h.move_axes(),"Left stick");
        settings.apply(ControlCommand::SetInputMethod(InputMethod::KeyboardMouse)).unwrap();
        let h=MappedHints::current(false,Some(&settings),true,Language::En).unwrap();
        assert_eq!(h.label(A::FleetBoard),"F12");
        settings.apply(ControlCommand::SetInputMethod(InputMethod::Gamepad)).unwrap();
        settings.apply(ControlCommand::SetSwapSticks(true)).unwrap();
        let h=MappedHints::current(false,Some(&settings),false,Language::En).unwrap();
        assert_eq!(h.label(A::FleetBoard),"X/Square");
        assert_eq!(h.move_axes(),"Right stick");
        assert_eq!(h.look(),"Left stick");
        rebind_pad(&mut settings,A::FleetBoard,GamepadButton::DPadLeft);
        let h=MappedHints::current(false,Some(&settings),false,Language::De).unwrap();
        assert_eq!(h.label(A::FleetBoard),"Steuerkreuz links");
        let h=MappedHints::current(false,Some(&settings),false,Language::En).unwrap();
        assert_eq!(h.label(A::FleetBoard),"D-pad left");
    }
    fn menu_alternatives(settings:&ControlSettings,target:A,actions:&[A])->ControlSettings{
        let mut table:toml::Value=toml::from_str(&settings.to_toml().unwrap()).unwrap();
        let rows=table.get_mut("bindings").unwrap().as_array_mut().unwrap();
        let keys=actions.iter().map(|action|rows[*action as usize]["keys"].as_array().unwrap().first().unwrap().clone()).collect();
        rows[target as usize]["keys"]=toml::Value::Array(keys);
        ControlSettings::from_toml(&toml::to_string(&table).unwrap()).unwrap()
    }
    #[test]
    fn menu_hints_keep_usable_aliases_and_first_priority_back(){
        let root=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let profiles=FleetProfiles::load_for_global(&root,262_144).unwrap();
        let f=Fleet::new_unified(profiles,DVec3::Y,DVec3::X,false).unwrap();
        let defaults=ControlSettings::default();
        for sources in [[A::FleetGarage,A::MenuActivate],[A::MenuActivate,A::FleetGarage]]{
            let settings=menu_alternatives(&defaults,A::MenuActivate,&sources);
            let h=MappedHints::current(false,Some(&settings),false,Language::En).unwrap();
            assert_eq!(h.menu_label(A::MenuActivate,&f),"Enter");
            // Both actual alternatives are usable semantic events, but the
            // G edge also hits the earlier garage toggle in control_authority.
            let mut keys=ButtonInput::default();let mouse=ButtonInput::default();
            keys.press(KeyCode::Enter);
            assert!(settings.just_pressed(A::MenuActivate,&keys,&mouse));
            assert!(!settings.just_pressed(A::FleetGarage,&keys,&mouse));
            keys.release(KeyCode::Enter);keys.clear();keys.press(KeyCode::KeyG);
            assert!(settings.just_pressed(A::MenuActivate,&keys,&mouse));
            assert!(settings.just_pressed(A::FleetGarage,&keys,&mouse));
        }
        let settings=menu_alternatives(&defaults,A::MenuActivate,&[A::FleetRecenter,A::MenuActivate]);
        let h=MappedHints::current(false,Some(&settings),false,Language::De).unwrap();
        assert_eq!(h.menu_label(A::MenuActivate,&f),"C/Enter");
        let settings=menu_alternatives(&defaults,A::MenuActivate,&[A::FleetSlot1,A::FleetGarage]);
        let h=MappedHints::current(false,Some(&settings),false,Language::De).unwrap();
        assert_eq!(h.menu_label(A::MenuActivate,&f),"Tastenkonflikt");
        let settings=menu_alternatives(&defaults,A::MenuBack,&[A::FleetGarage,A::FleetSlot1]);
        let h=MappedHints::current(false,Some(&settings),false,Language::En).unwrap();
        assert_eq!(h.menu_label(A::MenuBack,&f),"G/1");
        // MenuBack always consumes and returns before either shared edge.
        let mut settings=defaults;
        rebind_pad(&mut settings,A::MenuActivate,GamepadButton::Start);
        let h=MappedHints::current(false,Some(&settings),true,Language::En).unwrap();
        assert_eq!(h.menu_label(A::MenuActivate,&f),"Binding conflict");
        assert_eq!(h.menu_label(A::OpenJournal,&f),"Unbound");
    }
    #[test]
    fn mapped_menu_collision_and_flight_context_are_not_guessed(){
        let root=PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        let legacy=Fleet::new(FleetProfiles::load(&root).unwrap(),DVec3::Y,DVec3::X,false);
        let profiles=FleetProfiles::load_for_global(&root,262_144).unwrap();
        let f=Fleet::new_unified(profiles,DVec3::Y,DVec3::X,false).unwrap();
        let mut settings=ControlSettings::default();
        rebind(&mut settings,A::MenuActivate,KeyCode::KeyG);
        let h=MappedHints::current(false,Some(&settings),false,Language::En).unwrap();
        assert_eq!(h.menu_label(A::MenuActivate,&f),"Binding conflict");
        assert_eq!(h.menu_label(A::MenuBack,&f),"Esc");
        rebind(&mut settings,A::MenuActivate,KeyCode::Digit1);
        let h=MappedHints::current(false,Some(&settings),false,Language::En).unwrap();
        assert_eq!(h.menu_label(A::MenuActivate,&f),"Binding conflict");
        rebind(&mut settings,A::MenuActivate,KeyCode::F11);
        rebind(&mut settings,A::FlightClimb,KeyCode::F12);
        let h=MappedHints::current(false,Some(&settings),false,Language::De).unwrap();
        assert_eq!(h.menu_label(A::MenuActivate,&f),"F11");
        // Flight context is only selected by a real unified road-suspension
        // or arcade-aircraft profile; ordinary vertical travel stays Fleet.
        assert_eq!(h.pitch(&legacy,UFO),"Leertaste/Strg L");
        assert!(f.profiles.road_suspension(0).is_some());
        assert_eq!(h.pitch(&f,0),"F12/Strg L");
        assert!(f.arcade_aircraft(PLANE));
        assert_eq!(h.pitch(&f,PLANE),"F12/Strg L");
        assert_eq!(h.pitch(&f,UFO),"Leertaste/Strg L");
    }
}
