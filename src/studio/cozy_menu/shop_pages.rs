//! E349 only: presentation and navigation over the existing fieldbook DTOs.
//! No shop authority, inferred prices, balance or second purchase receiver.
use super::*;

const GROUPS:usize=4;
const RIBBON:usize=3;
const SHOP_ROWS:usize=5;
/// View-only typed terms from the actual current offer. No balance or game
/// action is reconstructed from localized strings.
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum CatalogViewRole { Local, Guest, Sandbox }
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum CatalogHeat {
    Direct { area_m2_s:f64, reach_m:f64 },
    Configured { area_m2_pulse:f64, cadence_s:f64, reach_m:f64 },
}
impl CatalogHeat {
    pub fn from_offer(budget:f64,step:f64,reach:f64,configured:bool)->Option<Self>{
        if !budget.is_finite()||budget<=0.||!step.is_finite()||step<=0.||!reach.is_finite()||reach<=0.{return None;}
        if configured {Some(Self::Configured{area_m2_pulse:budget,cadence_s:step,reach_m:reach})}
        else{let area_m2_s=budget/step;(area_m2_s.is_finite()&&area_m2_s>0.).then_some(Self::Direct{area_m2_s,reach_m:reach})}
    }
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct CatalogLive{
    pub owned:bool,pub equipped:bool,pub price_euros:Option<f64>,pub heat:Option<CatalogHeat>,pub role:CatalogViewRole,
}
/// Separate live read to avoid rebuilding controls or losing focus while
/// automatic robots keep earning funds. No independent wallet or command.
#[derive(Resource,Clone,Copy,Debug,PartialEq)]
pub struct ForestBookShopWallet{pub balance:f64}
#[derive(Component,Clone,Copy)]
pub(super) enum ShopWalletText{Balance,After}

use super::brand::{self, CREAM, WARM};
const ALBUM: &str="ui/alw/shop/equipment-stage.png";
const INDUSTRY: &str="ui/alw/shop/industry-stage.png";

#[derive(Component)]
pub(super) struct ShopOrderBinding {
    id:String,
    price:String,
    verb:CatalogActionLabel,
    live:Option<CatalogLive>,
}
/// Exactly the visible purchase/equip row. Current ownership, funds and
/// placement are additionally revalidated by the unchanged native receiver.
pub(super) fn selected_order(state:&FieldState,data:&BookData,binding:&ShopOrderBinding)->Option<String>{
    if state.hidden||state.page!=Page::Shop{return None;}
    data.catalog.get(state.catalog_index).filter(|item|
        shop_order_available(item)&&item.id==binding.id&&item.price_label==binding.price&&item.action_label==binding.verb
        &&item.live==binding.live)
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
    data.catalog.iter().position(|i|valid(i)&&shop_order_available(i)&&i.action_label==CatalogActionLabel::PurchaseRequest&&!i.live.is_some_and(|r|r.owned))
        .or_else(||data.catalog.iter().position(|i|valid(i)&&i.action_label==CatalogActionLabel::PurchaseRequest&&!i.live.is_some_and(|r|r.owned)))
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
fn shop_order_available(item:&CatalogItem)->bool{
    item.available&&matches!(item.action_label,CatalogActionLabel::PurchaseRequest|CatalogActionLabel::Equip)
        &&!item.live.is_some_and(|r|r.equipped)
}
/// The 14 canonical tools fit in four categories of at most five rows.
/// Future catalogue rows stay inspectable through explicit page endpoints.
fn shop_members_on_page(members:&[usize],index:usize)->&[usize]{
    let at=members.iter().position(|&i|i==index).unwrap_or(0);
    let start=at/SHOP_ROWS*SHOP_ROWS;
    &members[start..members.len().min(start+SHOP_ROWS)]
}
fn shop_price(item:&CatalogItem,lang:Language)->String{
    if let Some(live)=item.live{
        if live.equipped{return lang.text("Ausgerüstet","Equipped").into();}
        if live.owned{return lang.text("Im Besitz","Owned").into();}
        if live.role==CatalogViewRole::Sandbox&&live.heat.is_some(){return lang.text("Sandbox: kostenlos","Sandbox: free").into();}
        if let Some(price)=live.price_euros.filter(|p|p.is_finite()&&*p>=0.){return format!("{} €",lang.plain_decimal(price,2));}
    }
    item.price_label.clone()
}
fn shop_caption(item:&CatalogItem,lang:Language)->&'static str{
    if let Some(live)=item.live{
        if live.equipped{return lang.text("Ausgerüstet","Equipped");}
        if live.owned&&matches!(item.action_label,CatalogActionLabel::Equip|CatalogActionLabel::PurchaseRequest){return lang.text("Ausrüsten","Equip");}
        if item.action_label==CatalogActionLabel::PurchaseRequest{
            return match live.role{
                CatalogViewRole::Local=>lang.text("Kaufen","Buy"),
                CatalogViewRole::Guest=>lang.text("Kauf anfragen","Request purchase"),
                CatalogViewRole::Sandbox=>lang.text("Freischalten","Unlock"),
            };
        }
    }
    item.action_label.text(lang)
}
fn post_buy_balance(item:&CatalogItem,wallet:Option<f64>)->Option<f64>{
    let wallet=wallet.filter(|v|v.is_finite()&&*v>=0.)?;
    let live=item.live?;
    if !shop_order_available(item)||live.owned||live.equipped||live.role==CatalogViewRole::Sandbox
        ||item.action_label!=CatalogActionLabel::PurchaseRequest{return None;}
    let price=live.price_euros.filter(|v|v.is_finite()&&*v>=0.&&*v<=wallet)?;
    Some(wallet-price)
}
/// Direct and configured effects have different canonical units; never use
/// a guessed DPS conversion or present theoretical maxima as actual receipts.
fn heat_summary(heat:CatalogHeat,lang:Language)->(String,String){
    match heat{
        CatalogHeat::Direct{area_m2_s,reach_m}=> (
            format!("{} m²/s",lang.plain_decimal(area_m2_s,3)),
            format!("{} m",lang.plain_decimal(reach_m,2))),
        CatalogHeat::Configured{area_m2_pulse,cadence_s,reach_m}=> (
            format!("{} {} / {} s",lang.plain_decimal(area_m2_pulse,3),lang.text("m²/Impuls","m²/pulse"),lang.plain_decimal(cadence_s,2)),
            format!("{} m",lang.plain_decimal(reach_m,2))),
    }
}
fn selected_comparison(data:&BookData,item:&CatalogItem)->Option<(usize,CatalogHeat,CatalogHeat)>{
    let candidate=item.live?.heat?;
    let (index,baseline)=data.catalog.iter().enumerate().find_map(|(i,row)|{
        let actual=row.live?;
        (actual.equipped&&row.id!=item.id).then_some((i,actual.heat?))
    })?;
    Some((index,baseline,candidate))
}
fn receipt_balance(wallet:Option<Res<ForestBookShopWallet>>)->Option<f64>{
    wallet.as_ref().map(|w|w.balance).filter(|v|v.is_finite()&&*v>=0.)
}
/// Repaint only two localized readouts as the actual wallet changes. No
/// optimistic ownership, debit or resource change is made by this system.
pub(super) fn update_shop_wallet(wallet:Option<Res<ForestBookShopWallet>>,data:Res<BookData>,state:Res<FieldState>,
    language:Option<Res<ForestBookLanguage>>,mut labels:Query<(&ShopWalletText,&mut Text)>)
{
    if state.hidden||state.page!=Page::Shop{return;}
    let changed=wallet.as_ref().is_none_or(|v|v.is_changed())||data.is_changed()||state.is_changed()
        ||language.as_ref().is_some_and(|v|v.is_changed());
    let balance=receipt_balance(wallet);
    let lang=language.as_ref().map_or(Language::De,|v|v.0);
    let current=data.catalog.get(state.catalog_index);
    for (field,mut label) in &mut labels{
        if !changed&&!label.is_added(){continue;}
        let value=match field{
            ShopWalletText::Balance=>balance.map(|v|format!("{} €",lang.plain_decimal(v,2)))
                .unwrap_or_else(||lang.text("Nicht bestätigt","Not confirmed").into()),
            ShopWalletText::After=>current.and_then(|r|post_buy_balance(r,balance)).map(|v|format!("{} {} €",lang.text("Nach Kauf voraussichtlich:","Estimated after purchase:"),lang.plain_decimal(v,2)))
                .unwrap_or_default(),
        };
        if label.0!=value{label.0=value;}
    }
}
fn shop_heading(c:&mut Commands,p:Entity,a:&Art,server:&AssetServer,lang:Language){
    image(c,p,a,"alw-logo",37.,20.,234.,105.);
    text(c,p,a,lang.text("Werkbank","Workbench"),280.,32.,670.,45.,true,CREAM);
    text(c,p,a,lang.text("Ausrüstung für den nächsten Schritt.","Gear for the next step."),284.,88.,700.,21.,false,brand::MUTED);
    panel(c,p,server,1070.,28.,286.,95.);
    text(c,p,a,lang.text("BESTÄTIGTE TEAMKASSE","CONFIRMED TEAM FUNDS"),1090.,39.,250.,15.,true,brand::ICE);
    let e=text(c,p,a,lang.text("Nicht bestätigt","Not confirmed"),1090.,72.,250.,28.,true,WARM);
    c.entity(e).insert(ShopWalletText::Balance);
}
fn shop_footer(c:&mut Commands,p:Entity,a:&Art,lang:Language,buttons:&mut Vec<(Action,Entity)>,native_access:bool){
    if native_access{
        compact(c,p,a,Action::Industry,lang.text("Versorgung & Forschung >","Supply & research >"),[42.,680.,420.,57.],false,true,40,buttons);
        compact(c,p,a,Action::Back,lang.text("< Zurück","< Back"),[475.,680.,225.,57.],false,true,41,buttons);
    }else{
        compact(c,p,a,Action::Back,lang.text("< Zurück","< Back"),[42.,680.,658.,57.],false,true,41,buttons);
    }
}
fn shop_row(c:&mut Commands,p:Entity,a:&Art,server:&AssetServer,item:&CatalogItem,index:usize,selected:bool,y:f32,lang:Language,buttons:&mut Vec<(Action,Entity)>,order:i32){
    // Secondary rows remain dark regardless of selected state; independent
    // selected marker/focus ring from the shared brand, not a second UI owner.
    let state=if selected{brand::State::Selected}else{brand::State::Normal};
    let key=Action::ShopSelect(index);
    let name=lang.equipment_name(&item.id,&item.name);
    let e=c.spawn((ChildOf(p),Name::new(name.clone()),Button,key,Hovered::default(),BrandedAction,
        TabIndex(order),a.button(brand::Tone::Secondary,state),pos(42.,y,658.,72.))).id();
    if selected{c.entity(e).insert(BrandedSelected);}
    buttons.push((key,e));
    art(c,e,server,catalog_art(item,96),13.,7.,58.,58.);
    // Separate non-interactive content preserves the semantic accent colors.
    // Shared button style recolors its direct labels only; all row actions
    // are always inspectable even when their actual purchase is unavailable.
    let content=c.spawn((ChildOf(e),Pickable::IGNORE,pos(0.,0.,658.,72.))).id();
    text(c,content,a,&name,84.,7.,364.,21.,true,CREAM);
    let status=shop_price(item,lang);
    let color=if item.live.is_some_and(|r|r.owned){brand::SUCCESS}else if shop_order_available(item){WARM}else{brand::MUTED};
    text(c,content,a,&status,457.,11.,186.,19.,true,color);
    text(c,content,a,&item.availability_label,85.,39.,555.,15.,false,if shop_order_available(item){brand::ICE}else{brand::MUTED});
    let ring=image(c,e,a,"alw-focus",-2.,-2.,662.,76.);
    c.entity(ring).insert((Ring(e),Visibility::Hidden));
}
fn shop_primary(c:&mut Commands,p:Entity,a:&Art,item:&CatalogItem,lang:Language,buttons:&mut Vec<(Action,Entity)>){
    let enabled=shop_order_available(item);
    let visual=if enabled{brand::State::Normal}else{brand::State::Disabled};
    let caption=shop_caption(item,lang);
    let e=c.spawn((ChildOf(p),Name::new(caption),Button,Action::Order,Hovered::default(),BrandedAction,Primary,
        a.button(brand::Tone::Primary,visual),pos(725.,680.,630.,57.))).id();
    if enabled{c.entity(e).insert((TabIndex(35),ShopOrderBinding{id:item.id.clone(),price:item.price_label.clone(),verb:item.action_label,live:item.live}));buttons.push((Action::Order,e));}
    else{c.entity(e).insert(InteractionDisabled);}
    let label=if item.live.is_some_and(|v|v.owned||v.equipped){caption.into()}
        else if item.live.and_then(|v|v.price_euros).is_some(){format!("{caption}  ·  {}",shop_price(item,lang))}
        else{caption.into()};
    text(c,e,a,&label,22.,13.,590.,24.,true,if enabled{INK}else{brand::MUTED});
    let ring=image(c,e,a,"alw-focus",-2.,-2.,634.,61.);c.entity(ring).insert((Ring(e),Visibility::Hidden));
}
/// Current already-authored GLB catalogue illustrations are retained as a
/// detail-sized candidate only for exact known identity, never an unknown ID.
/// Individually approved art will replace it through the official alias map.
fn shop_hero_art(item:&CatalogItem)->(String,bool){
    if let Some(path)=brand::approved_icon_path(&item.id,192){return (path,true);}
    match item.id.as_str(){
        "atem"|"feuerstock"|"feuerzeug"|"sturmfeuerzeug"|"bunsenbrenner"|"unkrautbrenner"|"doppel_unkrautbrenner"
        |"flammenwerfer"|"grosser_flammenwerfer"|"lava_gun"|"lavawerfer"|"plasmapistole"|"plasmagewehr"|"plasmawerfer"|"jetpack"=>
            (format!("ui/catalog/{}.png",item.id),false),
        _=>(item.illustration.clone(),true),
    }
}
pub(super) fn render_shop(c:&mut Commands,p:Entity,a:&Art,server:&AssetServer,state:&mut FieldState,data:&BookData,lang:Language,buttons:&mut Vec<(Action,Entity)>,native_access:bool){
    shop_heading(c,p,a,server,lang);
    let Some(index)=data.catalog.get(state.catalog_index).map(|_|state.catalog_index).or_else(||recommended(data,None)) else {
        text(c,p,a,lang.text("Noch kein bestätigter Katalog.","No confirmed catalogue yet."),46.,210.,1285.,29.,true,CREAM);
        shop_footer(c,p,a,lang,buttons,native_access);return;
    };
    state.catalog_index=index;let item=&data.catalog[index];let group=tool_category(&item.id);
    let mut available=[false;GROUPS];for row in &data.catalog{available[tool_category(&row.id)as usize]=true;}
    for g in 0..GROUPS as u8{
        compact(c,p,a,Action::ShopCategory(g),tool_group_label(g,lang),[42.+165.*f32::from(g),142.,158.,55.],g==group,available[g as usize],10+i32::from(g),buttons);
    }
    let members=group_members(&data.catalog,group,|i|tool_category(&i.id));
    let page=shop_members_on_page(&members,index);
    text(c,p,a,&format!("{}  ·  {} {}",tool_group_label(group,lang),members.len(),lang.text("Werkzeuge","tools")),46.,207.,420.,17.,true,brand::ICE);
    text(c,p,a,lang.text("PREIS / BESITZ","PRICE / OWNERSHIP"),496.,207.,200.,15.,true,brand::ICE);
    for (slot,&i) in page.iter().enumerate(){shop_row(c,p,a,server,&data.catalog[i],i,i==index,234.+80.*slot as f32,lang,buttons,20+slot as i32);}
    if members.len()>SHOP_ROWS{
        compact(c,p,a,Action::ShopPrev,"<",[42.,637.,54.,39.],false,previous_next(&members,index,false).is_some(),18,buttons);
        compact(c,p,a,Action::Browse,">",[646.,637.,54.,39.],false,previous_next(&members,index,true).is_some(),29,buttons);
        let at=members.iter().position(|&i|i==index).map_or(0,|i|i+1);
        text(c,p,a,&format!("{} {at} / {}",lang.text("Eintrag","Item"),members.len()),111.,645.,520.,16.,false,brand::MUTED);
    }
    let title=lang.equipment_name(&item.id,&item.name);
    text(c,p,a,&format!("{}   ·   {:02} / {:02}",lang.text("AUSGEWÄHLTES WERKZEUG","SELECTED TOOL"),index+1,data.catalog.len()),725.,142.,630.,15.,true,brand::ICE);
    text(c,p,a,&title,725.,172.,630.,35.,true,CREAM);
    let (hero,square)=shop_hero_art(item);
    panel(c,p,server,725.,230.,310.,230.);
    if square{art(c,p,server,ALBUM,772.,238.,215.,215.);art(c,p,server,hero,788.,254.,183.,183.);}
    else{art(c,p,server,hero,742.,247.,276.,200.);}
    let price=shop_price(item,lang);
    text(c,p,a,&price,1060.,231.,288.,30.,true,WARM);
    if let Some(heat)=item.live.and_then(|r|r.heat){
        let (performance,reach)=heat_summary(heat,lang);
        text(c,p,a,lang.text("MAXIMALE AUFTAUFLÄCHE","MAX. THAWED AREA"),1060.,283.,288.,15.,true,brand::ICE);
        text(c,p,a,&performance,1060.,307.,288.,28.,true,CREAM);
        text(c,p,a,&format!("{} {reach}",lang.text("Reichweite:","Reach:")),1060.,384.,288.,21.,false,brand::MUTED);
    }else{text(c,p,a,&item.caption,1060.,294.,288.,21.,false,CREAM);}
    if let Some((prior,now,next))=selected_comparison(data,item){
        let baseline=&data.catalog[prior];
        let title=lang.equipment_name(&baseline.id,&baseline.name);
        text(c,p,a,&format!("{} {title}",lang.text("VERGLEICH MIT","COMPARE WITH")),725.,474.,630.,17.,true,brand::ICE);
        let (now_power,now_reach)=heat_summary(now,lang);let (next_power,next_reach)=heat_summary(next,lang);
        text(c,p,a,lang.text("Aktuell","Current"),725.,505.,298.,16.,false,brand::MUTED);
        text(c,p,a,lang.text("Auswahl","Selected"),1060.,505.,298.,16.,true,WARM);
        text(c,p,a,&now_power,725.,529.,298.,22.,true,CREAM);text(c,p,a,&next_power,1060.,529.,298.,22.,true,WARM);
        text(c,p,a,&format!("{} {now_reach}",lang.text("Reichweite:","Reach:")),725.,568.,298.,18.,false,brand::MUTED);
        text(c,p,a,&format!("{} {next_reach}",lang.text("Reichweite:","Reach:")),1060.,568.,298.,18.,true,WARM);
    }else{
        text(c,p,a,lang.text("Kein bestätigtes anderes aktives Werkzeug zum Vergleich.","No other confirmed equipped tool to compare."),725.,505.,630.,19.,false,brand::MUTED);
    }
    text(c,p,a,&item.availability_label,725.,609.,630.,19.,true,if shop_order_available(item){brand::SUCCESS}else{brand::MUTED});
    if !state.notice.is_empty(){text(c,p,a,&state.notice,725.,637.,630.,16.,false,brand::ICE);}
    shop_primary(c,p,a,item,lang,buttons);
    let balance=text(c,p,a,"",727.,745.,628.,16.,false,brand::MUTED);c.entity(balance).insert(ShopWalletText::After);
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
            action_label:verb,available,availability_label:"actual status".into(),live:None}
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
    #[test]fn every_current_row_is_directly_selectable_and_future_pages_have_no_gaps(){
        let ids=[0,1,2,3,4];for i in ids{assert_eq!(shop_members_on_page(&ids,i),&ids);}
        let future=[0,1,2,3,4,5,6];assert_eq!(shop_members_on_page(&future,4),&future[..5]);assert_eq!(shop_members_on_page(&future,5),&future[5..]);
    }
    #[test]fn typed_live_purchase_compare_and_after_balance_never_use_guessed_values(){
        let mut baseline=item("feuerzeug",CatalogActionLabel::PurchaseRequest,"owned",true);
        baseline.live=Some(CatalogLive{owned:true,equipped:true,price_euros:None,
            heat:CatalogHeat::from_offer(0.18*0.05,0.05,0.8,false),role:CatalogViewRole::Local});
        let mut chosen=item("sturmfeuerzeug",CatalogActionLabel::PurchaseRequest,"localized quote",true);
        chosen.live=Some(CatalogLive{owned:false,equipped:false,price_euros:Some(9.),
            heat:CatalogHeat::from_offer(0.45*0.05,0.05,1.2,false),role:CatalogViewRole::Local});
        let data=BookData{catalog:vec![baseline.clone(),chosen.clone()],..default()};
        assert_eq!(selected_comparison(&data,&chosen).unwrap().0,0);
        assert!(!shop_order_available(&baseline));assert_eq!(post_buy_balance(&chosen,Some(10.)),Some(1.));
        assert_eq!(post_buy_balance(&chosen,None),None);assert_eq!(post_buy_balance(&chosen,Some(8.99)),None);
        assert_eq!(post_buy_balance(&baseline,Some(10.)),None);
        chosen.available=false;assert_eq!(post_buy_balance(&chosen,Some(10.)),None);chosen.available=true;
        chosen.live.as_mut().unwrap().role=CatalogViewRole::Sandbox;assert_eq!(post_buy_balance(&chosen,Some(10.)),None);
        chosen.live=None;assert_eq!(post_buy_balance(&chosen,Some(10.)),None);
        assert!(CatalogHeat::from_offer(1.,0.,0.8,false).is_none());
        assert_eq!(CatalogHeat::from_offer(1.,2.,3.,true),Some(CatalogHeat::Configured{area_m2_pulse:1.,cadence_s:2.,reach_m:3.}));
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
        let old=ShopOrderBinding{id:"feuerzeug".into(),price:"10".into(),verb:CatalogActionLabel::PurchaseRequest,live:None};
        assert_eq!(selected_order(&ui,&data,&old).as_deref(),Some("feuerzeug"));
        data.catalog[0].price_label="11".into();assert!(selected_order(&ui,&data,&old).is_none());
        data.catalog[0]=item("sturmfeuerzeug",CatalogActionLabel::PurchaseRequest,"10",true);assert!(selected_order(&ui,&data,&old).is_none());
        data.catalog[0]=item("feuerzeug",CatalogActionLabel::Equip,"10",true);assert!(selected_order(&ui,&data,&old).is_none());
        data.catalog[0]=item("feuerzeug",CatalogActionLabel::PurchaseRequest,"10",false);assert!(selected_order(&ui,&data,&old).is_none());
        // A live quote/ownership/active-state change may leave the very same
        // localized displayed price; the typed binding must still fail closed.
        data.catalog[0]=item("feuerzeug",CatalogActionLabel::PurchaseRequest,"10",true);
        data.catalog[0].live=Some(CatalogLive{owned:false,equipped:false,price_euros:Some(10.),heat:None,role:CatalogViewRole::Local});
        let current=ShopOrderBinding{id:"feuerzeug".into(),price:"10".into(),verb:CatalogActionLabel::PurchaseRequest,live:data.catalog[0].live};
        assert_eq!(selected_order(&ui,&data,&current).as_deref(),Some("feuerzeug"));
        data.catalog[0].live.as_mut().unwrap().price_euros=Some(10.00001);assert!(selected_order(&ui,&data,&current).is_none());
        data.catalog[0].live=current.live;data.catalog[0].live.as_mut().unwrap().equipped=true;assert!(selected_order(&ui,&data,&current).is_none());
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
