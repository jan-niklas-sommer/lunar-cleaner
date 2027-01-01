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
pub(super) struct ShopWalletText;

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
/// The main menu's readability fade, closed further because the shop also
/// carries its right half over bright snow.
pub(super) fn backdrop()->bevy::ui::BackgroundGradient{
    use bevy::ui::{ColorStop,LinearGradient};
    let tone=|alpha|Color::srgba(0.047,0.114,0.133,alpha);
    LinearGradient::new(LinearGradient::TO_RIGHT,vec![ColorStop::new(tone(0.97),percent(0)),
        ColorStop::new(tone(0.95),percent(52)),ColorStop::new(tone(0.90),percent(100))]).into()
}
/// Soft inlay on an ivory page; no second frame inside the painted sheet.
fn inlay(c:&mut Commands,p:Entity,x:f32,y:f32,w:f32,h:f32){
    c.spawn((ChildOf(p),Pickable::IGNORE,BackgroundColor(INK.with_alpha(0.07)),
        Node{border_radius:BorderRadius::all(px(24.)),..pos(x,y,w,h)}));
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
    c.entity(e).insert(ShortPlaque);
    if selected{c.entity(e).insert((Primary,BrandedSelected));}
    if enabled{c.entity(e).insert(TabIndex(order));buttons.push((key,e));}
    else{c.entity(e).insert(InteractionDisabled);}
    let size=if w<54.{21.}else if w<120.{14.}else{19.};
    // Tabs keep the same text position whether or not they carry the plaque,
    // whose ice cap needs the first quarter of its height.
    let left=if w<54.{14.}else{h*0.44};
    let t=action_text(c,e,a,label,left,(h-size*1.36)*0.5,w-left-6.,size,material.ink);
    c.entity(t).insert(TextLayout::justify(Justify::Center));
    plaque_ring(c,a,e,w,h);e
}
/// Real state picture comes from the shared style system in the same frame
/// chain; never flash a boxed default before it.
fn unpainted(a:&Art,tone:brand::Tone,state:brand::State)->ImageNode{
    let mut image=a.button(tone,state);image.color=Color::NONE;image
}
#[allow(clippy::too_many_arguments)]
fn tabs(c:&mut Commands,p:Entity,a:&Art,lang:Language,current:u8,available:[bool;GROUPS],industry:bool,buttons:&mut Vec<(Action,Entity)>){
    for group in 0..GROUPS as u8{
        let selected=group==current;
        let label=if industry{industry_group_label(group,lang)}else{tool_group_label(group,lang)};
        let key=if industry{Action::IndustryCategory(group)}else{Action::ShopCategory(group)};
        compact(c,p,a,key,label,[74.+111.*f32::from(group),232.,108.,48.],selected,available[group as usize],10+i32::from(group),buttons);
    }
}
fn page_turns(c:&mut Commands,p:Entity,a:&Art,members:&[usize],index:usize,industry:bool,lang:Language,buttons:&mut Vec<(Action,Entity)>){
    let (prev,next)=if industry{(Action::IndustryPrev,Action::IndustryNext)}else{(Action::ShopPrev,Action::Browse)};
    let prev_enabled=previous_next(members,index,false).is_some();let next_enabled=previous_next(members,index,true).is_some();
    let e=compact(c,p,a,prev,"‹",[74.,283.,48.,52.],false,prev_enabled,20,buttons);
    c.entity(e).insert(Name::new(lang.text("Vorheriger Eintrag","Previous item")));
    let e=compact(c,p,a,next,"›",[468.,283.,48.,52.],false,next_enabled,24,buttons);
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
    // Current categories are 5/4/5/1. Only a future expanded one uses
    // four-row pages, leaving a true full-height Prev/Next hit target.
    let rows=if members.len()>SHOP_ROWS{SHOP_ROWS-1}else{SHOP_ROWS};
    let start=at/rows*rows;
    &members[start..members.len().min(start+rows)]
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
/// Keep the same canonical display precision without visually repeating zero
/// padding. These strings are outputs only; no buy logic parses them.
fn number(lang:Language,value:f64,places:usize)->String{
    let formatted=lang.plain_decimal(value,places);
    if places==0{return formatted;}
    formatted.trim_end_matches('0').trim_end_matches([',','.']).to_owned()
}
fn heat_value(heat:CatalogHeat,lang:Language)->String{
    match heat{
        CatalogHeat::Direct{area_m2_s,..}=>format!("{} m²/s",number(lang,area_m2_s,3)),
        CatalogHeat::Configured{area_m2_pulse,..}=>format!("{} {}",number(lang,area_m2_pulse,3),lang.text("m²/Impuls","m²/pulse")),
    }
}
fn heat_detail(heat:CatalogHeat,lang:Language,compact:bool)->String{
    let reach_label=if compact{lang.text("Rw.","Reach")}else{lang.text("Reichweite","Reach")};
    match heat{
        CatalogHeat::Direct{reach_m,..}=>format!("{reach_label} {} m",number(lang,reach_m,2)),
        CatalogHeat::Configured{reach_m,cadence_s,..}=>if compact{
            format!("{reach_label} {} m · {} {}",number(lang,reach_m,2),number(lang,cadence_s,2),lang.text("s/Imp.","s/pulse"))
        }else{format!("{reach_label} {} m · {} {} s",number(lang,reach_m,2),lang.text("Takt","Cycle"),number(lang,cadence_s,2))},
    }
}
/// Normalize only precisely like units. Area per accepted impulse is not a
/// per-second production rate. For unlike units there is no shared bar or arrow.
fn heat_bar_values(now:CatalogHeat,next:CatalogHeat)->Option<(f32,f32)>{
    let (a,b)=match (now,next){
        (CatalogHeat::Direct{area_m2_s:a,..},CatalogHeat::Direct{area_m2_s:b,..})=>(a,b),
        (CatalogHeat::Configured{area_m2_pulse:a,..},CatalogHeat::Configured{area_m2_pulse:b,..})=>(a,b),
        _=>return None,
    };
    if !a.is_finite()||!b.is_finite()||a<=0.||b<=0.{return None;}
    let max=a.max(b);Some(((a/max) as f32,(b/max) as f32))
}
/// Direction denotes the current equipment and inspected selection, never
/// a numeric inequality (including equal or weaker offers). Different units
/// get separate captions and no shared scale/arrow.
fn comparison_labels(lang:Language,like_units:bool)->(&'static str,Option<&'static str>){
    if like_units{
        (lang.text("Aktuell → Auswahl (max.)","Current → selected (max.)"),Some("→"))
    }else{
        (lang.text("Aktuell | Auswahl (max.)","Current | selected (max.)"),None)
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
/// One wallet readout, updated in-place during ordinary confirmed income.
/// No optimistic ownership, debit, projected balance or second wallet.
pub(super) fn update_shop_wallet(wallet:Option<Res<ForestBookShopWallet>>,data:Res<BookData>,state:Res<FieldState>,
    language:Option<Res<ForestBookLanguage>>,mut labels:Query<&mut Text,With<ShopWalletText>>)
{
    if state.hidden||state.page!=Page::Shop{return;}
    let changed=wallet.as_ref().is_none_or(|v|v.is_changed())||data.is_changed()||state.is_changed()
        ||language.as_ref().is_some_and(|v|v.is_changed());
    let balance=receipt_balance(wallet);
    let lang=language.as_ref().map_or(Language::De,|v|v.0);
    for mut label in &mut labels{
        if !changed&&!label.is_added(){continue;}
        let value=balance.map(|v|format!("{} €",lang.plain_decimal(v,2)))
            .unwrap_or_else(||lang.text("Nicht bestätigt","Not confirmed").into());
        if label.0!=value{label.0=value;}
    }
}
fn shop_heading(c:&mut Commands,p:Entity,a:&Art,server:&AssetServer,lang:Language,layout:ShopLayout){
    let narrow=layout==ShopLayout::Compact;
    let (logo,title,money,seal,size)=if narrow{
        ([16.,9.,96.,48.],[118.,14.,300.,28.],[396.,16.,176.,23.],[578.,13.,30.,30.],23.)
    }else{
        ([42.,18.,210.,105.],[280.,28.,720.,54.],[1032.,42.,262.,30.],[1307.,38.,48.,48.],30.)
    };
    image(c,p,a,"alw-logo",logo[0],logo[1],logo[2],logo[3]);
    heading_text(c,p,a,lang.text("Werkbank","Workbench"),title[0],title[1],title[2],title[3],CREAM);
    art(c,p,server,brand::BRAND_SEAL,seal[0],seal[1],seal[2],seal[3]);
    let e=action_text(c,p,a,lang.text("Nicht bestätigt","Not confirmed"),money[0],money[1],money[2],size,WARM);
    c.entity(e).insert((ShopWalletText,Name::new(lang.text("Bestätigte Teamkasse","Confirmed team funds")),TextLayout::justify(Justify::Right)));
}
/// All current rows and actions stay at >=50 logical pixels in the compact
/// sheet; wide actions use 76. No generic narrow-mode tiny-text scaling.
fn shop_nav(c:&mut Commands,p:Entity,a:&Art,key:Action,label:&str,rect:[f32;4],selected:bool,enabled:bool,order:i32,small:bool,buttons:&mut Vec<(Action,Entity)>){
    let [x,y,w,h]=rect;
    let tone=if selected{brand::Tone::Primary}else{brand::Tone::Secondary};
    let visual=if !enabled{brand::State::Disabled}else if selected{brand::State::Selected}else{brand::State::Normal};
    let e=c.spawn((ChildOf(p),Name::new(label.to_owned()),Button,key,Hovered::default(),BrandedAction,PlainAction,
        unpainted(a,tone,visual),pos(x,y,w,h))).id();
    if selected{c.entity(e).insert((Primary,BrandedSelected));}
    if enabled{c.entity(e).insert(TabIndex(order));buttons.push((key,e));}else{c.entity(e).insert(InteractionDisabled);}
    let multiline=label.contains('\n');
    // Measured final Nunito: 17px is 24px line metrics; at 16px two
    // lines are 46px. Never place 48+6 logical pixels in a 50px control.
    let tab=matches!(key,Action::ShopCategory(_));
    let size=if small{if multiline{16.}else{17.}}else if tab{21.}else{23.};
    let label_y=if multiline{2.}else{(h-size*1.4)*0.5};
    // A category's lettering clears the plaque's ice cap also while it is
    // unselected, so nothing jumps when the selection moves.
    let left=if tab{h*0.46}else{6.};
    let t=action_text(c,e,a,label,left,label_y,w-left-6.,size,if selected&&enabled{INK}else if enabled{CREAM}else{brand::MUTED});
    c.entity(t).insert(TextLayout::justify(Justify::Center));
    plaque_ring(c,a,e,w,h);
}
fn shop_footer(c:&mut Commands,p:Entity,a:&Art,lang:Language,buttons:&mut Vec<(Action,Entity)>,native_access:bool,layout:ShopLayout){
    let narrow=layout==ShopLayout::Compact;
    if native_access{
        let (back,industry)=if narrow{([16.,410.,94.,50.],[116.,410.,186.,50.])}else{([42.,676.,258.,76.],[310.,676.,390.,76.])};
        shop_nav(c,p,a,Action::Back,lang.text("< Zurück","< Back"),back,false,true,40,narrow,buttons);
        let label=if narrow{lang.text("Versorgung &\nForschung","Supply &\nresearch")}else{lang.text("Versorgung & Forschung >","Supply & research >")};
        shop_nav(c,p,a,Action::Industry,label,industry,false,true,41,narrow,buttons);
    }else{
        let back=if narrow{[16.,410.,286.,50.]}else{[42.,676.,658.,76.]};
        shop_nav(c,p,a,Action::Back,lang.text("< Zurück","< Back"),back,false,true,40,narrow,buttons);
    }
}
fn lock_mark(c:&mut Commands,p:Entity,x:f32,y:f32,size:f32,ink:Color){
    let border=UiRect::all(px(if size<20.{1.5}else{2.}));
    // Simple unmistakable padlock glyph built from the same semantic UI
    // primitives, never dependent on a missing emoji or unapproved artwork.
    for (dx,dy,w,h,r) in [(0.22,0.,0.56,0.65,0.3),(0.,0.38,1.,0.62,0.15)]{
        c.spawn((ChildOf(p),Pickable::IGNORE,BackgroundColor(if dy>0.{ink.with_alpha(0.35)}else{Color::NONE}),BorderColor::all(ink),
            Node{border,border_radius:BorderRadius::all(px(size*r)),..pos(x+size*dx,y+size*dy,size*w,size*h)}));
    }
}
fn shop_row(c:&mut Commands,p:Entity,a:&Art,server:&AssetServer,item:&CatalogItem,index:usize,selected:bool,y:f32,lang:Language,buttons:&mut Vec<(Action,Entity)>,order:i32,layout:ShopLayout){
    let narrow=layout==ShopLayout::Compact;
    let key=Action::ShopSelect(index);
    let name=lang.equipment_name(&item.id,&item.name);
    let locked=!shop_order_available(item)&&!item.live.is_some_and(|r|r.equipped);
    let (x,w,h)=if narrow{(16.,286.,50.)}else{(42.,658.,76.)};
    let label=format!("{name} · {} · {}",shop_price(item,lang),item.availability_label);
    let e=c.spawn((ChildOf(p),Name::new(label),Button,key,Hovered::default(),BrandedAction,PlainAction,
        TabIndex(order),unpainted(a,brand::Tone::Secondary,brand::State::Hover),pos(x,y,w,h))).id();
    // The inspected row carries the main-menu plaque; keyboard focus keeps
    // its own outline. Other rows are lettering above a quiet hairline.
    if selected{c.entity(e).insert(BrandedSelected);}
    else{c.spawn((ChildOf(e),Pickable::IGNORE,BackgroundColor(brand::ICE.with_alpha(0.16)),pos(h*0.3,h+1.,w-h*0.6,1.)));}
    buttons.push((key,e));
    let (icon_x,icon_y,icon_size)=if narrow{(6.,7.,36.)}else{(13.,6.,64.)};
    art(c,e,server,catalog_art(item,if narrow{96}else{128}),icon_x,icon_y,icon_size,icon_size);
    // One row title and one state/value, no repeated availability paragraph.
    // Existing semantic lock reason is carried by Name and shown on inspect.
    let content=c.spawn((ChildOf(e),Pickable::IGNORE,pos(0.,0.,w,h))).id();
    let (nx,ny,nw,ns,sx,sy,sw,ss)=if narrow{(46.,0.,133.,16.,184.,14.,84.,15.)}else{(91.,21.,355.,25.,450.,23.,175.,22.)};
    let name_ink=if selected{INK}else{CREAM};
    if narrow{
        // Static font measurement: every real DE/EN tool name fits in one
        // or two Nunito-16 lines (max128px, line height23). Center the actual
        // wrapped node, not an estimated string-length heuristic.
        let title_area=c.spawn((ChildOf(content),Pickable::IGNORE,Node{align_items:AlignItems::Center,..pos(nx,0.,nw,h)})).id();
        let label=action_text(c,title_area,a,&name,0.,0.,nw,ns,name_ink);
        c.entity(label).insert(Node{width:px(nw),height:Val::Auto,flex_shrink:0.,..default()});
    }else{action_text(c,content,a,&name,nx,ny,nw,ns,name_ink);}
    let status=if narrow&&item.live.is_some_and(|r|r.role==CatalogViewRole::Sandbox&&r.heat.is_some()&&!r.owned){lang.text("Kostenlos","Free").to_owned()}
        else{shop_price(item,lang)};
    let owned=item.live.is_some_and(|r|r.owned);
    let color=match (selected,!locked&&owned,!locked&&shop_order_available(item)){
        (true,true,_)=>brand::IVORY_SUCCESS,(true,_,true)=>brand::IVORY_ACCENT,(true,..)=>brand::IVORY_TEXT,
        (false,true,_)=>brand::SUCCESS,(false,_,true)=>WARM,(false,..)=>brand::MUTED,
    };
    let t=action_text(c,content,a,&status,sx,sy,sw,ss,color);c.entity(t).insert(TextLayout::justify(Justify::Right));
    if locked{if narrow{lock_mark(c,content,176.,17.,12.,color);}else{lock_mark(c,content,440.,27.,20.,color);}}
    plaque_ring(c,a,e,w,h);
}
fn shop_primary(c:&mut Commands,p:Entity,a:&Art,item:&CatalogItem,lang:Language,buttons:&mut Vec<(Action,Entity)>,layout:ShopLayout){
    let narrow=layout==ShopLayout::Compact;
    let enabled=shop_order_available(item);
    let visual=if enabled{brand::State::Normal}else{brand::State::Disabled};
    let caption=shop_caption(item,lang);
    let (x,y,w,h)=if narrow{(314.,410.,294.,50.)}else{(725.,676.,630.,76.)};
    let price=item.live.and_then(|v|(!v.owned&&!v.equipped).then_some(v.price_euros).flatten());
    let name=if price.is_some(){format!("{caption} · {}",shop_price(item,lang))}else{caption.to_owned()};
    let e=c.spawn((ChildOf(p),Name::new(name),Button,Action::Order,Hovered::default(),BrandedAction,PlainAction,Primary,
        unpainted(a,brand::Tone::Primary,visual),pos(x,y,w,h))).id();
    if enabled{c.entity(e).insert((TabIndex(35),ShopOrderBinding{id:item.id.clone(),price:item.price_label.clone(),verb:item.action_label,live:item.live}));buttons.push((Action::Order,e));}
    else{c.entity(e).insert(InteractionDisabled);}
    let guest=item.live.is_some_and(|v|v.role==CatalogViewRole::Guest);
    let size=if narrow{if guest{16.}else{20.}}else{31.};
    let ink=if enabled{INK}else{brand::MUTED};
    // The approved ivory plaque has substantial carved snow/ice caps at
    // both ends. Keep the exact semantic label and amount in its safe middle
    // also during hover, press, disabled and when the old fallback is used.
    let (left,right,price_width)=if narrow{(46.,30.,110.)}else{(70.,45.,225.)};
    let ty=(h-size*1.25)*0.5;
    if price.is_some(){
        let price_x=w-right-price_width;
        let compact_guest=narrow&&guest&&item.action_label==CatalogActionLabel::PurchaseRequest;
        let shown=if compact_guest{lang.text("Kauf\nanfragen","Request\npurchase")}else{caption};
        action_text(c,e,a,shown,left,if compact_guest{2.}else{ty},price_x-left-8.,size,ink);
        let price_size=if narrow{20.}else{size};
        let t=action_text(c,e,a,&shop_price(item,lang),price_x,(h-price_size*1.25)*0.5,price_width,price_size,ink);
        c.entity(t).insert(TextLayout::justify(Justify::Right));
    }else{
        let t=action_text(c,e,a,caption,left,ty,w-left-right,size,ink);
        c.entity(t).insert(TextLayout::justify(Justify::Center));
    }
    plaque_ring(c,a,e,w,h);
}
/// Current already-authored GLB catalogue illustrations are retained as a
/// detail-sized candidate only for exact known identity, never an unknown ID.
/// Individually approved art will replace it through the official alias map.
/// The wide hero covers 300 logical px, i.e. 400-720 physical px on real
/// monitors; anything below the 512 px raster would be magnified and blurry.
fn shop_hero_art(item:&CatalogItem,narrow:bool)->(String,bool){
    if let Some(path)=brand::approved_icon_path(&item.id,if narrow{192}else{512}){return (path,true);}
    match item.id.as_str(){
        "atem"|"feuerstock"|"feuerzeug"|"sturmfeuerzeug"|"bunsenbrenner"|"unkrautbrenner"|"doppel_unkrautbrenner"
        |"flammenwerfer"|"grosser_flammenwerfer"|"lava_gun"|"lavawerfer"|"plasmapistole"|"plasmagewehr"|"plasmawerfer"|"jetpack"=>
            (format!("ui/catalog/{}.png",item.id),false),
        _=>(item.illustration.clone(),true),
    }
}
fn bar(c:&mut Commands,p:Entity,x:f32,y:f32,w:f32,h:f32,fraction:f32,color:Color){
    c.spawn((ChildOf(p),Pickable::IGNORE,BackgroundColor(brand::EDGE),Node{border_radius:BorderRadius::all(px(h*0.5)),..pos(x,y,w,h)}));
    let fill=w*fraction.clamp(0.,1.);
    if fill>0.{c.spawn((ChildOf(p),Pickable::IGNORE,BackgroundColor(color),Node{border_radius:BorderRadius::all(px(h*0.5)),..pos(x,y,fill,h)}));}
}
fn shop_compare(c:&mut Commands,p:Entity,a:&Art,server:&AssetServer,data:&BookData,item:&CatalogItem,lang:Language,layout:ShopLayout){
    let narrow=layout==ShopLayout::Compact;
    let (x,y,w)=if narrow{(314.,276.,294.)}else{(725.,476.,630.)};
    if let Some((prior,now,next))=selected_comparison(data,item){
        let baseline=&data.catalog[prior];let ratios=heat_bar_values(now,next);
        let (header,separator)=comparison_labels(lang,ratios.is_some());
        action_text(c,p,a,header,x,y-2.,w,if narrow{17.}else{22.},brand::ICE);
        let (ix,iy,isize,tx,ty,tw,fs,bary,barw,barh,details_y,detail_size)=if narrow{
            (0.,22.,25.,29.,23.,111.,16.,48.,104.,7.,58.,15.)
        }else{(0.,36.,48.,59.,38.,246.,26.,76.,222.,11.,93.,18.)};
        let right=x+if narrow{154.}else{345.};
        for (row,heat,left,color,fraction) in [(baseline,now,x,brand::ICE,ratios.map(|v|v.0)),(item,next,right,WARM,ratios.map(|v|v.1))]{
            let val=heat_value(heat,lang);
            // Long configured numbers get their own line at compact size, so
            // native units remain legible instead of converting to DPS.
            let configured=matches!(heat,CatalogHeat::Configured{..});
            let (vx,vw,size,icon_size)=if narrow&&configured{(left+21.,118.,16.,18.)}else{(left+tx,tw,fs,isize)};
            art(c,p,server,catalog_art(row,if narrow{64}else{96}),left+ix,y+iy,icon_size,icon_size);
            action_text(c,p,a,&val,vx,y+ty-2.,vw,size,color);
            if let Some(f)=fraction{bar(c,p,left+if narrow{15.}else{tx},y+bary,barw,barh,f,color);}
            text(c,p,a,&heat_detail(heat,lang,narrow),left,y+details_y,if narrow{145.}else{310.},detail_size,false,brand::MUTED);
        }
        if let Some(separator)=separator{
            // The compact gutter is only 14 px; the existing Fira arrow
            // advances 12.6 px at 14 px. Keep it between the two value rows.
            let (offset,width,size)=if narrow{(140.,14.,14.)}else{(305.,40.,24.)};
            let t=text(c,p,a,separator,x+offset,y+if narrow{23.}else{37.},width,size,true,brand::MUTED);
            c.entity(t).insert(TextLayout::justify(Justify::Center));
        }
    }else if let Some(heat)=item.live.and_then(|r|r.heat){
        action_text(c,p,a,&heat_value(heat,lang),x,y+8.,w,if narrow{23.}else{32.},WARM);
        text(c,p,a,&heat_detail(heat,lang,narrow),x,y+if narrow{43.}else{58.},w,if narrow{17.}else{21.},false,brand::MUTED);
    }else{
        // Actual equipment without a heat offer (e.g. jetpack) keeps the one
        // real supplied caption. Unknown results never acquire a fake bar.
        text(c,p,a,&item.caption,x,y+10.,w,if narrow{17.}else{24.},false,CREAM);
    }
}
pub(super) fn render_shop(c:&mut Commands,p:Entity,a:&Art,server:&AssetServer,state:&mut FieldState,data:&BookData,lang:Language,buttons:&mut Vec<(Action,Entity)>,native_access:bool,layout:ShopLayout){
    let narrow=layout==ShopLayout::Compact;
    shop_heading(c,p,a,server,lang,layout);
    let Some(index)=data.catalog.get(state.catalog_index).map(|_|state.catalog_index).or_else(||recommended(data,None)) else {
        let (x,y,w,fs)=if narrow{(16.,140.,590.,22.)}else{(46.,210.,1285.,29.)};
        text(c,p,a,lang.text("Noch kein bestätigter Katalog.","No confirmed catalogue yet."),x,y,w,fs,true,CREAM);
        shop_footer(c,p,a,lang,buttons,native_access,layout);return;
    };
    state.catalog_index=index;let item=&data.catalog[index];let group=tool_category(&item.id);
    let mut available=[false;GROUPS];for row in &data.catalog{available[tool_category(&row.id)as usize]=true;}
    for g in 0..GROUPS as u8{
        let rect=if narrow{[16.+149.*f32::from(g),65.,143.,50.]}else{[42.+165.*f32::from(g),146.,158.,58.]};
        shop_nav(c,p,a,Action::ShopCategory(g),tool_group_label(g,lang),rect,g==group,available[g as usize],10+i32::from(g),narrow,buttons);
    }
    let members=group_members(&data.catalog,group,|i|tool_category(&i.id));
    let page=shop_members_on_page(&members,index);
    for (slot,&i) in page.iter().enumerate(){
        let y=if narrow{122.+54.*slot as f32}else{226.+82.*slot as f32};
        shop_row(c,p,a,server,&data.catalog[i],i,i==index,y,lang,buttons,20+slot as i32,layout);
    }
    if members.len()>SHOP_ROWS{
        let (prev,next,caption)=if narrow{([16.,342.,50.,50.],[252.,342.,50.,50.],[77.,356.,168.,17.])}
            else{([42.,568.,76.,76.],[624.,568.,76.,76.],[137.,590.,465.,22.])};
        shop_nav(c,p,a,Action::ShopPrev,"<",prev,false,previous_next(&members,index,false).is_some(),18,narrow,buttons);
        shop_nav(c,p,a,Action::Browse,">",next,false,previous_next(&members,index,true).is_some(),29,narrow,buttons);
        let at=members.iter().position(|&i|i==index).map_or(0,|i|i+1);
        let t=text(c,p,a,&format!("{at} / {}",members.len()),caption[0],caption[1],caption[2],caption[3],false,brand::MUTED);
        c.entity(t).insert(TextLayout::justify(Justify::Center));
    }
    // Large original item illustration; the highlighted left row already
    // identifies it, so no duplicate title, price or 'catalog view' label.
    let (hero,square)=shop_hero_art(item,narrow);
    if narrow{
        if square{art(c,p,server,ALBUM,386.,120.,150.,150.);art(c,p,server,hero,397.,131.,128.,128.);}
        else{art(c,p,server,hero,365.,129.,192.,139.);}
    }else{
        if square{art(c,p,server,ALBUM,867.,118.,346.,346.);art(c,p,server,hero,890.,141.,300.,300.);}
        else{art(c,p,server,hero,830.,145.,420.,304.);}
    }
    shop_compare(c,p,a,server,data,item,lang,layout);
    // One real problem/notice at a time; available rows need no explanatory
    // prose. Pending/error feedback always takes precedence over lock label.
    let feedback=if !state.notice.is_empty(){Some(state.notice.as_str())}
        else if !shop_order_available(item)&&!item.live.is_some_and(|v|v.equipped){Some(item.availability_label.as_str())}else{None};
    if let Some(feedback)=feedback{
        let (x,y,w,fs)=if narrow{(315.,368.,292.,15.)}else{(727.,620.,628.,20.)};
        text(c,p,a,feedback,x,y,w,fs,true,brand::MUTED);
    }
    shop_primary(c,p,a,item,lang,buttons,layout);
    shop_footer(c,p,a,lang,buttons,native_access,layout);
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
        let e=compact(c,p,a,Action::IndustrySelect(i),"",[x,283.,110.,52.],i==index,true,21+slot as i32,buttons);
        c.entity(e).insert(Name::new(card.title.clone()));
        let label=industry_ribbon_label(card,lang);
        let t=action_text(c,e,a,&label,22.,if label.contains('\n'){10.}else{17.},84.,12.,if i==index{INK}else{CREAM});
        c.entity(t).insert(TextLayout::justify(Justify::Center));
    }
    let e=text(c,p,a,&data.summary,83.,357.,426.,14.,false,INK);c.entity(e).insert(IndustryValue::Summary);
    inlay(c,p,74.,412.,442.,138.);
    let resolution=if matches!(row.command,ForestIndustryCommand::PurchaseRank{..}|ForestIndustryCommand::InspectRank{..}){96}else{192};
    let icon=industry_art(row).and_then(|id|brand::approved_icon_path(id,resolution));
    if let Some(path)=icon.as_ref(){
        art(c,p,server,INDUSTRY,79.,420.,113.,113.);
        art(c,p,server,path.clone(),86.,428.,99.,99.);
    }
    let x=if icon.is_some(){197.}else{89.};let w=500.-x;
    action_text(c,p,a,&row.title,x,420.,w,21.,INK);
    let e=text(c,p,a,&row.detail,x,470.,w,17.,false,INK);c.entity(e).insert(IndustryValue::Detail);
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
        let future=[0,1,2,3,4,5,6];assert_eq!(shop_members_on_page(&future,3),&future[..4]);assert_eq!(shop_members_on_page(&future,4),&future[4..]);
    }
    #[test]fn typed_live_purchase_compare_and_bars_never_use_guessed_units(){
        let mut baseline=item("feuerzeug",CatalogActionLabel::PurchaseRequest,"owned",true);
        baseline.live=Some(CatalogLive{owned:true,equipped:true,price_euros:None,
            heat:CatalogHeat::from_offer(0.18*0.05,0.05,0.8,false),role:CatalogViewRole::Local});
        let mut chosen=item("sturmfeuerzeug",CatalogActionLabel::PurchaseRequest,"localized quote",true);
        chosen.live=Some(CatalogLive{owned:false,equipped:false,price_euros:Some(9.),
            heat:CatalogHeat::from_offer(0.45*0.05,0.05,1.2,false),role:CatalogViewRole::Local});
        let data=BookData{catalog:vec![baseline.clone(),chosen.clone()],..default()};
        assert_eq!(selected_comparison(&data,&chosen).unwrap().0,0);
        assert!(!shop_order_available(&baseline));assert!(shop_order_available(&chosen));
        let (a,b)=heat_bar_values(baseline.live.unwrap().heat.unwrap(),chosen.live.unwrap().heat.unwrap()).unwrap();
        assert!((a-0.4).abs()<0.00001);assert_eq!(b,1.);
        let pulse=CatalogHeat::from_offer(1.,2.,3.,true).unwrap();
        assert!(heat_bar_values(pulse,chosen.live.unwrap().heat.unwrap()).is_none());
        let pulse_big=CatalogHeat::from_offer(4.,0.5,3.,true).unwrap();assert_eq!(heat_bar_values(pulse,pulse_big),Some((0.25,1.)));
        chosen.available=false;assert!(!shop_order_available(&chosen));chosen.available=true;
        chosen.live=None;assert!(selected_comparison(&data,&chosen).is_none());
        assert!(CatalogHeat::from_offer(1.,0.,0.8,false).is_none());
        assert_eq!(CatalogHeat::from_offer(1.,2.,3.,true),Some(CatalogHeat::Configured{area_m2_pulse:1.,cadence_s:2.,reach_m:3.}));
    }
    #[test]fn comparison_direction_never_claims_an_improvement_and_keeps_cadence(){
        let weaker=CatalogHeat::from_offer(1.,1.,0.8,false).unwrap();
        let stronger=CatalogHeat::from_offer(2.,1.,2.,false).unwrap();
        for (now,next,expected) in [
            (weaker,stronger,(0.5,1.)),(stronger,weaker,(1.,0.5)),(weaker,weaker,(1.,1.)),
        ]{
            let ratios=heat_bar_values(now,next);
            assert_eq!(ratios,Some(expected));
            assert_eq!(comparison_labels(Language::De,ratios.is_some()),("Aktuell → Auswahl (max.)",Some("→")));
            assert_eq!(comparison_labels(Language::En,ratios.is_some()),("Current → selected (max.)",Some("→")));
        }
        let pulse=CatalogHeat::from_offer(1.,2.,3.,true).unwrap();
        let same_area_different_cadence=CatalogHeat::from_offer(1.,4.,3.,true).unwrap();
        assert_eq!(heat_bar_values(pulse,same_area_different_cadence),Some((1.,1.)));
        assert_ne!(heat_detail(pulse,Language::En,true),heat_detail(same_area_different_cadence,Language::En,true));
        assert!(heat_bar_values(weaker,pulse).is_none());
        assert_eq!(comparison_labels(Language::De,false),("Aktuell | Auswahl (max.)",None));
        assert_eq!(comparison_labels(Language::En,false),("Current | selected (max.)",None));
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
