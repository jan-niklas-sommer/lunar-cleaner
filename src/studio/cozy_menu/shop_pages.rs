//! E349 only: presentation and navigation over the existing fieldbook DTOs.
//! No shop authority, inferred prices, balance or second purchase receiver.
use super::*;

const GROUPS:usize=4;
const RIBBON:usize=3;
use super::brand::{self, CREAM, WARM};
const ALBUM: &str="ui/alw/shop/equipment-stage.png";
const INDUSTRY: &str="ui/alw/shop/industry-stage.png";

#[derive(Component)]
pub(super) struct ShopOrderBinding {
    id:String,
    price:String,
    verb:CatalogActionLabel,
}
/// Exactly the visible purchase/equip row. Current ownership, funds and
/// placement are additionally revalidated by the unchanged native receiver.
pub(super) fn selected_order(state:&FieldState,data:&BookData,binding:&ShopOrderBinding)->Option<String>{
    if state.hidden||state.page!=Page::Shop{return None;}
    data.catalog.get(state.catalog_index).filter(|item|
        item.available&&item.id==binding.id&&item.price_label==binding.price&&item.action_label==binding.verb
        &&matches!(item.action_label,CatalogActionLabel::PurchaseRequest|CatalogActionLabel::Equip))
        .map(|item|item.id.clone())
}
fn tool_category(id:&str)->u8{
    match id{
        "atem"|"feuerstock"|"feuerzeug"|"sturmfeuerzeug"|"bunsenbrenner"=>0,
        "unkrautbrenner"|"doppel_unkrautbrenner"|"flammenwerfer"|"grosser_flammenwerfer"=>1,
        "lava_gun"|"lavawerfer"|"plasmapistole"|"plasmagewehr"|"plasmawerfer"=>2,
        // Jetpack and any future actual catalogue entries stay visible here.
        _=>3,
    }
}
fn tool_group_label(group:u8,lang:Language)->&'static str{
    match group{
        0=>lang.text("Start","Starter"),1=>lang.text("Brenner","Burners"),
        2=>lang.text("Lava/Plasma","Lava/Plasma"),_=>lang.text("Weitere","More"),
    }
}
fn recommended(data:&BookData,group:Option<u8>)->Option<usize>{
    let valid=|i:&CatalogItem|group.is_none_or(|g|g==tool_category(&i.id));
    data.catalog.iter().position(|i|valid(i)&&i.available&&i.action_label==CatalogActionLabel::PurchaseRequest)
        .or_else(||data.catalog.iter().position(|i|valid(i)&&i.action_label==CatalogActionLabel::PurchaseRequest))
        .or_else(||data.catalog.iter().position(|i|valid(i)))
}
fn group_members<T>(rows:&[T],group:u8,category:impl Fn(&T)->u8)->Vec<usize>{
    rows.iter().enumerate().filter_map(|(i,row)|(category(row)==group).then_some(i)).collect()
}
fn previous_next(members:&[usize],index:usize,forward:bool)->Option<usize>{
    let at=members.iter().position(|&i|i==index)?;
    let to=if forward{at.checked_add(1).filter(|&i|i<members.len())?}else{at.checked_sub(1)?};
    members.get(to).copied()
}
fn ribbon(members:&[usize],index:usize)->&[usize]{
    let at=members.iter().position(|&i|i==index).unwrap_or(0);
    let start=at.saturating_sub(1).min(members.len().saturating_sub(RIBBON));
    &members[start..members.len().min(start+RIBBON)]
}
fn apply_selection(state:&mut FieldState,next:Option<usize>,industry:bool,via:Action){
    if let Some(index)=next{
        let selected=if industry{&mut state.industry_index}else{&mut state.catalog_index};
        if *selected!=index{
            *selected=index;state.drawn=None;state.restore=Some(if industry{Action::IndustrySelect(index)}else{Action::ShopSelect(index)});
            state.notice.clear();
        }else{state.restore=Some(via);}
    }
}
pub(super) fn navigate_shop(state:&mut FieldState,data:&BookData,key:Action){
    let current=data.catalog.get(state.catalog_index);
    let target=match key{
        Action::ShopCategory(group) if (group as usize)<GROUPS=>recommended(data,Some(group)),
        Action::ShopSelect(index)=>data.catalog.get(index).map(|_|index),
        Action::Browse|Action::ShopPrev=>current.and_then(|row|{
            previous_next(&group_members(&data.catalog,tool_category(&row.id),|i|tool_category(&i.id)),state.catalog_index,key==Action::Browse)
        }),
        _=>None,
    };
    apply_selection(state,target,false,key);
}
fn industry_category(row:&ForestIndustryOption)->u8{
    use ForestIndustryCommand::*;
    match row.command{
        QuoteStorage|QuoteSolar{..}|QuoteGasTap{..}|QuotePipeline{..}|QuoteGasGenerator{..}=>1,
        QuoteRobot{..}|AssignRobot{..}|PauseRobot{..}|CancelRobot{..}=>2,
        PurchaseRank{..}|InspectRank{..}=>3,
        ReadOnly|QuoteStation{..}|ConfirmStation{..}|ConfirmOffer{..}=>0,
    }
}
fn industry_group_label(group:u8,lang:Language)->&'static str{
    match group{0=>lang.text("Übersicht","Overview"),1=>lang.text("Anlagen","Facilities"),
        2=>lang.text("Roboter","Robots"),_=>lang.text("Forschung","Research")}
}
pub(super) fn navigate_industry(state:&mut FieldState,data:&ForestBookIndustry,key:Action){
    let current=data.options.get(state.industry_index);
    let target=match key{
        Action::IndustryCategory(group) if (group as usize)<GROUPS=>
            data.options.iter().position(|o|industry_category(o)==group&&o.enabled)
            .or_else(||data.options.iter().position(|o|industry_category(o)==group)),
        Action::IndustrySelect(index)=>data.options.get(index).map(|_|index),
        Action::IndustryNext|Action::IndustryPrev=>current.and_then(|row|{
            previous_next(&group_members(&data.options,industry_category(row),industry_category),state.industry_index,key==Action::IndustryNext)
        }),
        _=>None,
    };
    apply_selection(state,target,true,key);
}
fn confirmed_offer(data:&ForestBookIndustry)->Option<(usize,ForestIndustryCommand)>{
    data.options.iter().enumerate().rev().find_map(|(i,row)|
        matches!(row.command,ForestIndustryCommand::ConfirmOffer{..}|ForestIndustryCommand::ConfirmStation{..})
            .then_some((i,row.command)))
}
/// Presentation key of what is actually painted. Never cache or infer funds.
/// Live detail/availability text still receives the canonical in-place updates.
#[derive(Clone,Debug,PartialEq,Eq)]
pub(super) struct IndustryPageKey{
    world:Option<(u64,u64)>, index:usize, selected:Option<(ForestIndustryCommand,String,bool)>,
    counts:[usize;GROUPS], ribbon:Vec<(usize,ForestIndustryCommand,String,bool)>,
    offer:Option<ForestIndustryCommand>,
}
pub(super) fn prepare_industry_selection(state:&mut FieldState,data:&ForestBookIndustry){
    let prior=state.drawn_industry.as_ref().filter(|k|k.world==data.world);
    let offer=confirmed_offer(data);
    // When the real owner produces a *new* reviewed offer, put that exact
    // confirmation in view; never submit it automatically. A user can still
    // navigate away after seeing it, and the original Back path cancels.
    if let Some((index,cmd))=offer{
        if prior.and_then(|k|k.offer)!=Some(cmd){
            state.industry_index=index;
            state.restore=Some(Action::IndustryOrder);
            return;
        }
    }
    // If rows were inserted/removed in front of a painted selection, follow
    // the same command/title when possible (not another row occupying index).
    if let Some(old)=prior.filter(|k|k.index==state.industry_index){
        if let Some((cmd,title,_))=&old.selected{
            if data.options.get(state.industry_index).is_none_or(|o|o.command!=*cmd||o.title!=*title){
                if let Some(index)=data.options.iter().position(|o|o.command==*cmd&&o.title==*title){
                    state.industry_index=index;return;
                }
            }
        }
    }
    state.industry_index=state.industry_index.min(data.options.len().saturating_sub(1));
}
pub(super) fn industry_page_key(data:&ForestBookIndustry,index:usize)->IndustryPageKey{
    let index=index.min(data.options.len().saturating_sub(1));
    let selected=data.options.get(index);
    let group=selected.map_or(0,industry_category);
    let mut counts=[0_usize;GROUPS];let mut ordinal=0_usize;
    for (i,row) in data.options.iter().enumerate(){
        let g=industry_category(row);counts[g as usize]+=1;
        if g==group&&i<index{ordinal+=1;}
    }
    // Only the visible ribbon is retained; no cloned array of all live
    // topology/robot rows when the current flow summary changes.
    let start=ordinal.saturating_sub(1).min(counts[group as usize].saturating_sub(RIBBON));
    let ribbon=data.options.iter().enumerate().filter(|(_,r)|industry_category(r)==group)
        .skip(start).take(RIBBON).map(|(i,row)|(i,row.command,row.title.clone(),row.enabled)).collect();
    IndustryPageKey{world:data.world,index,selected:selected.map(|o|(o.command,o.title.clone(),o.enabled)),
        counts,ribbon,offer:confirmed_offer(data).map(|(_,cmd)|cmd)}
}
/// Known exact E346 stable asset identities. Unknown future authored rows
/// use the original canonical illustration or stay image-free, never a
/// misleading generic weapon or machinery picture.
fn catalog_art(item:&CatalogItem,size:u16)->String{
    // WIP illustrations never enter the product unless this individual
    // canonical ID was approved. Preserve the authoritative old icon.
    brand::approved_icon_path(&item.id,u32::from(size)).unwrap_or_else(||item.illustration.clone())
}
fn industry_art(row:&ForestIndustryOption)->Option<&'static str>{
    use ForestIndustryCommand::*;
    match row.command{
        QuoteStorage=>Some("speicher"),QuoteSolar{..}=>Some("solarzelle"),QuoteGasTap{..}=>Some("gasanschluss"),
        QuotePipeline{..}=>Some("pipeline"),QuoteGasGenerator{..}=>Some("gasgenerator"),
        QuoteRobot{large:true}=>Some("grosser_roboter"),QuoteRobot{large:false}=>Some("kleiner_roboter"),
        PurchaseRank{track,..}|InspectRank{track,..}=>["thermodynamik","geologie","maschinenbau","robotik","plasmatechnologie"].get(usize::from(track)).copied(),
        // Generic ReadOnly and ConfirmOffer don't carry the actual object kind.
        // Do not guess it from translated presentation strings.
        _=>None,
    }
}
fn panel(c:&mut Commands,p:Entity,server:&AssetServer,x:f32,y:f32,w:f32,h:f32){
    let material=brand::material(brand::SurfaceKind::Card,brand::Tone::Secondary,brand::State::Normal);
    c.spawn((ChildOf(p),Pickable::IGNORE,material.image(server.load(material.path)),pos(x,y,w,h)));
}
fn art(c:&mut Commands,p:Entity,server:&AssetServer,path:impl Into<String>,x:f32,y:f32,w:f32,h:f32)->Entity{
    c.spawn((ChildOf(p),Pickable::IGNORE,ImageNode::new(server.load(path.into())),pos(x,y,w,h))).id()
}
/// Compact real focusable controls using the one fieldbook semantic Activate
/// and style systems. Selected state has both Primary styling and explicit text.
#[allow(clippy::too_many_arguments)]
fn compact(c:&mut Commands,p:Entity,a:&Art,key:Action,label:&str,box_:[f32;4],selected:bool,enabled:bool,order:i32,buttons:&mut Vec<(Action,Entity)>)->Entity{
    let [x,y,w,h]=box_;
    let tone=if selected{brand::Tone::Primary}else{brand::Tone::Secondary};
    let visual=if !enabled{brand::State::Disabled}else if selected{brand::State::Selected}else{brand::State::Normal};
    let material=brand::material(brand::SurfaceKind::Button,tone,visual);
    let e=c.spawn((ChildOf(p),Name::new(label.to_owned()),Button,key,Hovered::default(),BrandedAction,
        a.button(tone,visual),pos(x,y,w,h))).id();
    if selected{c.entity(e).insert((Primary,BrandedSelected));}
    if enabled{c.entity(e).insert(TabIndex(order));buttons.push((key,e));}
    else{c.entity(e).insert(InteractionDisabled);}
    let size=if w<54.{21.}else if w<120.{14.}else{19.};
    text(c,e,a,label,7.,if h<54.{(h-size*1.35)*0.5}else{6.},w-14.,size,true,material.ink);
    let ring=image(c,e,a,"alw-focus",-1.,-1.,w+2.,h+2.);
    c.entity(ring).insert((Ring(e),Visibility::Hidden));e
}
#[allow(clippy::too_many_arguments)]
fn tabs(c:&mut Commands,p:Entity,a:&Art,lang:Language,current:u8,available:[bool;GROUPS],industry:bool,buttons:&mut Vec<(Action,Entity)>){
    for group in 0..GROUPS as u8{
        let selected=group==current;
        let label=if industry{industry_group_label(group,lang)}else{tool_group_label(group,lang)};
        let title=if selected{format!("• {label}")}else{label.to_owned()};
        let key=if industry{Action::IndustryCategory(group)}else{Action::ShopCategory(group)};
        compact(c,p,a,key,&title,[74.+111.*f32::from(group),232.,108.,48.],selected,available[group as usize],10+i32::from(group),buttons);
    }
}
fn page_turns(c:&mut Commands,p:Entity,a:&Art,members:&[usize],index:usize,industry:bool,lang:Language,buttons:&mut Vec<(Action,Entity)>){
    let (prev,next)=if industry{(Action::IndustryPrev,Action::IndustryNext)}else{(Action::ShopPrev,Action::Browse)};
    let prev_enabled=previous_next(members,index,false).is_some();let next_enabled=previous_next(members,index,true).is_some();
    let e=compact(c,p,a,prev,"‹",[74.,283.,48.,56.],false,prev_enabled,20,buttons);
    c.entity(e).insert(Name::new(lang.text("Vorheriger Eintrag","Previous item")));
    let e=compact(c,p,a,next,"›",[468.,283.,48.,56.],false,next_enabled,24,buttons);
    c.entity(e).insert(Name::new(lang.text("Nächster Eintrag","Next item")));
    let at=members.iter().position(|&i|i==index).map_or(0,|i|i+1);
    // No wrapping carousel: count and explicit endpoints make progress clear.
    text(c,p,a,&format!("{}  {at}/{}",lang.text("Eintrag","Item"),members.len()),76.,340.,435.,12.,false,SECONDARY);
}
// The full actual item and price stay on the selected detail card. Short
// selector labels avoid rendering long German compound words over siblings.
fn abbreviate(title:&str,max:usize)->String{
    if title.chars().count()<=max{return title.to_owned();}
    title.chars().take(max.saturating_sub(1)).chain(std::iter::once('…')).collect()
}
fn tool_ribbon_label(item:&CatalogItem,lang:Language)->String{
    let short=match item.id.as_str(){
        "atem"=>lang.text("Atem","Breath"),"feuerstock"=>lang.text("Feuer-\nstein","Flint"),
        "feuerzeug"=>lang.text("Feuer-\nzeug","Lighter"),"sturmfeuerzeug"=>lang.text("Sturm-\nfeuer","Storm\nlighter"),
        "bunsenbrenner"=>lang.text("Bunsen","Bunsen"),"unkrautbrenner"=>lang.text("Unkraut","Weed\nburner"),
        "doppel_unkrautbrenner"=>lang.text("Doppel","Twin"),"flammenwerfer"=>lang.text("Flamme","Flamer"),
        "grosser_flammenwerfer"=>lang.text("Groß-\nflamme","Large\nflamer"),
        "lava_gun"=>lang.text("Lava-Gun","Lava gun"),"lavawerfer"=>lang.text("Lava-\nwerfer","Lava\nthrower"),
        "plasmapistole"=>lang.text("Plasma-\npistole","Plasma\npistol"),"plasmagewehr"=>lang.text("Plasma-\ngewehr","Plasma\nrifle"),
        "plasmawerfer"=>lang.text("Plasma-\nwerfer","Plasma\nthrower"),"jetpack"=>"Jetpack",
        _=>return abbreviate(&lang.equipment_name(&item.id,&item.name),8),
    };short.to_owned()
}
fn industry_ribbon_label(row:&ForestIndustryOption,lang:Language)->String{
    match row.command{
        ForestIndustryCommand::PurchaseRank{track,rank}|ForestIndustryCommand::InspectRank{track,rank}=>{
            let names=if lang==Language::De{["Thermo","Geologie","Maschinenbau","Robotik","Plasma"]}
                else{["Thermal","Geology","Engineering","Robotics","Plasma"]};
            let name=names.get(usize::from(track)).copied().unwrap_or(lang.text("Forschung","Research"));
            format!("{name}\n{} {rank}",lang.text("Rang","Rank"))
        }
        // Stable shortened display only: the exact full name is on the
        // actual detail card and Name of this focus/select entity.
        _=>{
            let mut first=String::new();let mut second=String::new();
            for w in row.title.split_whitespace(){
                if second.is_empty()&&(first.chars().count()+w.chars().count()+1)<=14{
                    if !first.is_empty(){first.push(' ');}
                    first.push_str(w);
                }else{if !second.is_empty(){second.push(' ');}second.push_str(w);}
            }
            if first.is_empty(){abbreviate(&row.title,14)}else if second.is_empty(){first}
            else{format!("{first}\n{}",abbreviate(&second,14))}
        }
    }
}
fn footer(c:&mut Commands,p:Entity,a:&Art,lang:Language,buttons:&mut Vec<(Action,Entity)>){
    compact(c,p,a,Action::Back,lang.text("‹  Zurück","‹  Back"),[74.,646.,442.,48.],false,true,40,buttons);
}
fn shop_footer(c:&mut Commands,p:Entity,a:&Art,lang:Language,buttons:&mut Vec<(Action,Entity)>,native_access:bool){
    if native_access{
        // Reuse the same actual fieldbook transition; Studio (no real native
        // access) never shows an affordance with no owner.
        compact(c,p,a,Action::Industry,lang.text("Versorgung & Forschung ›","Supply & research ›"),[74.,646.,282.,48.],false,true,39,buttons);
        compact(c,p,a,Action::Back,lang.text("‹ Zurück","‹ Back"),[362.,646.,154.,48.],false,true,40,buttons);
    }else{footer(c,p,a,lang,buttons);}
}
pub(super) fn render_shop(c:&mut Commands,p:Entity,a:&Art,server:&AssetServer,state:&mut FieldState,data:&BookData,lang:Language,buttons:&mut Vec<(Action,Entity)>,native_access:bool){
    let Some(index)=data.catalog.get(state.catalog_index).map(|_|state.catalog_index).or_else(||recommended(data,None)) else {
        text(c,p,a,lang.text("Noch kein bestätigter Katalog.","No confirmed catalogue yet."),83.,282.,425.,24.,true,INK);
        shop_footer(c,p,a,lang,buttons,native_access);return;
    };
    state.catalog_index=index;let item=&data.catalog[index];let group=tool_category(&item.id);
    let mut available=[false;GROUPS];for row in &data.catalog{available[tool_category(&row.id)as usize]=true;}
    tabs(c,p,a,lang,group,available,false,buttons);
    let members=group_members(&data.catalog,group,|i|tool_category(&i.id));page_turns(c,p,a,&members,index,false,lang,buttons);
    for (slot,&i) in ribbon(&members,index).iter().enumerate(){
        let row=&data.catalog[i];let selected=i==index;
        let label=lang.equipment_name(&row.id,&row.name);
        let x=126.+114.*slot as f32;
        // Every thumbnail points to the exact current stable catalogue row.
        let e=compact(c,p,a,Action::ShopSelect(i),"",[x,283.,110.,56.],selected,true,21+slot as i32,buttons);
        c.entity(e).insert(Name::new(label.clone()));
        art(c,e,server,catalog_art(row,96),5.,7.,37.,37.);
        text(c,e,a,&tool_ribbon_label(row,lang),44.,7.,64.,13.,true,if selected{INK}else{CREAM});
    }
    panel(c,p,server,74.,357.,442.,170.);
    art(c,p,server,ALBUM,84.,361.,146.,146.);
    art(c,p,server,catalog_art(item,192),92.,369.,130.,130.);
    let title=lang.equipment_name(&item.id,&item.name);
    text(c,p,a,&title,236.,366.,264.,23.,true,CREAM);
    text(c,p,a,&item.price_label,236.,408.,264.,21.,true,WARM);
    text(c,p,a,&item.caption,236.,446.,263.,17.,false,CREAM);
    let owned=matches!(item.action_label,CatalogActionLabel::Equipped|CatalogActionLabel::Equip);
    text(c,p,a,&item.availability_label,84.,532.,425.,16.,owned,SECONDARY);
    // A real neighboring catalogue row is the baseline; no invented
    // percentage, performance stat bar, affordability or next-tier price.
    if let Some(prior)=index.checked_sub(1).and_then(|i|data.catalog.get(i)){
        if !prior.caption.is_empty()&&prior.caption.chars().count()<57&&item.availability_label.chars().count()<92
            &&prior.id!="jetpack"&&item.id!="jetpack"{
            let compare=format!("{} {}",lang.text("Vorher:","Previous:"),prior.caption);
            text(c,p,a,&compare,84.,568.,425.,13.,false,SECONDARY);
        }
    }
    let caption=item.action_label.text(lang);
    let e=action_sized(c,p,a,Action::Order,caption,"icon-settings",591.,true,0,52.);
    c.entity(e).insert(ShopOrderBinding{id:item.id.clone(),price:item.price_label.clone(),verb:item.action_label});
    if item.available&&matches!(item.action_label,CatalogActionLabel::Equip|CatalogActionLabel::PurchaseRequest){
        buttons.push((Action::Order,e));
    }else{c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}
    shop_footer(c,p,a,lang,buttons,native_access);
}
fn industry_caption(command:ForestIndustryCommand,lang:Language)->&'static str{
    use ForestIndustryCommand::*;
    match command{
        ConfirmOffer{..}|ConfirmStation{..}=>lang.text("Kauf bestätigen","Confirm purchase"),
        PurchaseRank{..}=>lang.text("Rang erforschen","Research rank"),AssignRobot{..}=>lang.text("Route zuweisen","Assign route"),
        PauseRobot{paused:true,..}=>lang.text("Pausieren","Pause"),PauseRobot{paused:false,..}=>lang.text("Fortsetzen","Continue"),
        CancelRobot{..}=>lang.text("Auftrag beenden","Cancel job"),ReadOnly|InspectRank{..}=>lang.text("Nur Ansicht","Read only"),
        _=>lang.text("Angebot prüfen","Review offer"),
    }
}
pub(super) fn render_industry(c:&mut Commands,p:Entity,a:&Art,server:&AssetServer,state:&mut FieldState,data:Option<&ForestBookIndustry>,lang:Language,buttons:&mut Vec<(Action,Entity)>){
    let Some(data)=data else{
        text(c,p,a,lang.text("Keine bestätigte Versorgungs- oder Forschungsautorität.","No confirmed supply or research authority."),83.,286.,426.,23.,true,INK);footer(c,p,a,lang,buttons);return;
    };
    let Some(row)=data.options.get(state.industry_index)else{
        let e=text(c,p,a,&data.summary,83.,258.,426.,18.,false,INK);c.entity(e).insert(IndustryValue::Summary);
        text(c,p,a,lang.text("Noch keine bestätigten Angebote.","No confirmed offers yet."),83.,390.,426.,23.,true,INK);footer(c,p,a,lang,buttons);return;
    };
    let index=state.industry_index;let group=industry_category(row);
    let mut available=[false;GROUPS];for i in &data.options{available[industry_category(i)as usize]=true;}
    tabs(c,p,a,lang,group,available,true,buttons);
    let members=group_members(&data.options,group,industry_category);
    page_turns(c,p,a,&members,index,true,lang,buttons);
    for (slot,&i) in ribbon(&members,index).iter().enumerate(){
        let card=&data.options[i];let x=126.+114.*slot as f32;
        // Actual title, even locked/read-only options can be inspected.
        let e=compact(c,p,a,Action::IndustrySelect(i),"",[x,283.,110.,56.],i==index,true,21+slot as i32,buttons);
        c.entity(e).insert(Name::new(card.title.clone()));
        text(c,e,a,&industry_ribbon_label(card,lang),7.,6.,98.,13.,true,if i==index{INK}else{CREAM});
    }
    let e=text(c,p,a,&data.summary,83.,357.,426.,14.,false,INK);c.entity(e).insert(IndustryValue::Summary);
    panel(c,p,server,74.,412.,442.,138.);
    let resolution=if matches!(row.command,ForestIndustryCommand::PurchaseRank{..}|ForestIndustryCommand::InspectRank{..}){96}else{192};
    let icon=industry_art(row).and_then(|id|brand::approved_icon_path(id,resolution));
    if let Some(path)=icon.as_ref(){
        art(c,p,server,INDUSTRY,79.,420.,113.,113.);
        art(c,p,server,path.clone(),86.,428.,99.,99.);
    }
    let x=if icon.is_some(){197.}else{89.};let w=500.-x;
    text(c,p,a,&row.title,x,420.,w,21.,true,CREAM);
    let e=text(c,p,a,&row.detail,x,470.,w,17.,false,CREAM);c.entity(e).insert(IndustryValue::Detail);
    let e=text(c,p,a,&row.availability,83.,555.,426.,16.,false,SECONDARY);c.entity(e).insert(IndustryValue::Availability);
    if matches!(row.command,ForestIndustryCommand::ReadOnly|ForestIndustryCommand::InspectRank{..}){
        // Absolutely no guest action entity/binding.
        text(c,p,a,lang.text("Nur Ansicht • keine Aktion","Read only • no action"),83.,600.,426.,18.,true,SECONDARY);
    }else{
        let e=action_sized(c,p,a,Action::IndustryOrder,industry_caption(row.command,lang),"icon-settings",591.,true,0,52.);
        if let Some(world)=data.world.filter(|_|row.enabled){
            c.entity(e).insert(IndustryButtonBinding{world,command:row.command});buttons.push((Action::IndustryOrder,e));
        }else{c.entity(e).insert(InteractionDisabled).remove::<TabIndex>();}
    }
    footer(c,p,a,lang,buttons);
}
#[cfg(test)]
mod tests{
    use super::*;
    fn item(id:&str,verb:CatalogActionLabel,price:&str,available:bool)->CatalogItem{
        CatalogItem{id:id.into(),name:id.into(),caption:"actual terms".into(),illustration:"native.png".into(),price_label:price.into(),
            action_label:verb,available,availability_label:"actual status".into()}
    }
    #[test]fn category_navigation_includes_locked_and_future_items_and_prefers_real_next_purchase(){
        let data=BookData{catalog:vec![item("atem",CatalogActionLabel::Equipped,"owned",false),
            item("feuerzeug",CatalogActionLabel::PurchaseRequest,"10",true),
            item("unkrautbrenner",CatalogActionLabel::PurchaseRequest,"20",false),
            item("future",CatalogActionLabel::Unavailable,"-",false)],..default()};
        let mut ui=FieldState::default();ui.page=Page::Shop;ui.catalog_index=usize::MAX;
        assert_eq!(recommended(&data,None),Some(1));
        navigate_shop(&mut ui,&data,Action::ShopCategory(1));assert_eq!(ui.catalog_index,2);
        navigate_shop(&mut ui,&data,Action::Browse);assert_eq!(ui.catalog_index,2); // no meaningless wrapping
        navigate_shop(&mut ui,&data,Action::ShopCategory(3));assert_eq!(ui.catalog_index,3);
        navigate_shop(&mut ui,&data,Action::ShopCategory(0));assert_eq!(ui.catalog_index,1);
        navigate_shop(&mut ui,&data,Action::ShopPrev);assert_eq!(ui.catalog_index,0);
    }
    #[test]fn unapproved_icon_and_completed_rank_keep_read_only_presentation(){
        let row=item("e349-test-unapproved",CatalogActionLabel::Unavailable,"-",false);
        assert_eq!(catalog_art(&row,192),row.illustration);
        let done=ForestIndustryOption{command:ForestIndustryCommand::InspectRank{track:3,rank:3},
            title:"Robotik".into(),detail:"Owned".into(),availability:"Confirmed".into(),enabled:false};
        assert_eq!(industry_category(&done),3);
        assert_eq!(industry_art(&done),Some("robotik"));
        assert_eq!(industry_caption(done.command,Language::En),"Read only");
    }
    #[test]fn stale_tool_button_never_buys_a_different_id_price_or_verb(){
        let mut data=BookData{catalog:vec![item("feuerzeug",CatalogActionLabel::PurchaseRequest,"10",true)],..default()};
        let ui=FieldState{page:Page::Shop,..default()};
        let old=ShopOrderBinding{id:"feuerzeug".into(),price:"10".into(),verb:CatalogActionLabel::PurchaseRequest};
        assert_eq!(selected_order(&ui,&data,&old).as_deref(),Some("feuerzeug"));
        data.catalog[0].price_label="11".into();assert!(selected_order(&ui,&data,&old).is_none());
        data.catalog[0]=item("sturmfeuerzeug",CatalogActionLabel::PurchaseRequest,"10",true);assert!(selected_order(&ui,&data,&old).is_none());
        data.catalog[0]=item("feuerzeug",CatalogActionLabel::Equip,"10",true);assert!(selected_order(&ui,&data,&old).is_none());
        data.catalog[0]=item("feuerzeug",CatalogActionLabel::PurchaseRequest,"10",false);assert!(selected_order(&ui,&data,&old).is_none());
    }
    #[test]fn new_confirmed_offer_is_selected_not_dispatched_and_survives_list_edits(){
        let row=|cmd:ForestIndustryCommand,title:&str|ForestIndustryOption{command:cmd,title:title.into(),detail:"actual".into(),availability:"actual".into(),enabled:true};
        let mut data=ForestBookIndustry{world:Some((7,9)),summary:"actual".into(),options:vec![row(ForestIndustryCommand::QuoteStorage,"Storage")]};
        let mut ui=FieldState{page:Page::Industry,..default()};
        ui.drawn_industry=Some(industry_page_key(&data,0));
        data.options.push(row(ForestIndustryCommand::ConfirmOffer{serial:88},"Confirm storage"));
        prepare_industry_selection(&mut ui,&data);assert_eq!(ui.industry_index,1);
        ui.drawn_industry=Some(industry_page_key(&data,1));
        navigate_industry(&mut ui,&data,Action::IndustryCategory(1));assert_eq!(ui.industry_index,0);
        prepare_industry_selection(&mut ui,&data);assert_eq!(ui.industry_index,0);
        data.options[1].command=ForestIndustryCommand::ConfirmOffer{serial:89};
        prepare_industry_selection(&mut ui,&data);assert_eq!(ui.industry_index,1);
    }
}
