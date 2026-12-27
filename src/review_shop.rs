//! Opt-in E77 UI acceptance. Native HWND driver performs the mouse actions;
//! this only provisions an isolated fresh Solo fixture, observes real layout
//! and authority receipts, and can arrange a deterministic same-tick race.
use super::{Capture, snap_fixture_pose};
use crate::{
    balancing::Balancing,
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::{HudLines, InputMode},
    menu::widgets::WidgetKey,
    session::{GameState, LocalPlayer, Players, Role, SimSet, TickActions, types::*},
    shop::{Inventory, PurchaseFeedback, ShopOrigin},
};
use bevy::{
    camera::RenderTarget,
    input_focus::InputFocus,
    math::DVec3,
    picking::hover::Hovered,
    prelude::*,
    text::TextLayoutInfo,
    ui::{CalculatedClip, ComputedUiRenderTargetInfo, ComputedUiTargetCamera, InteractionDisabled, UiGlobalTransform, UiSystems},
    ui_widgets::ScrollArea,
    window::{PrimaryWindow, WindowRef},
};

#[derive(Resource, Default)]
struct ShopReview {
    ready: bool,
    raced: bool,
    rejected_at: Option<std::time::Instant>,
    restored: bool,
}

pub(super) fn install(app: &mut App, case: &str) {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--solo")
        && !args
            .iter()
            .any(|a| a == "--load-save" || a == "--save-and-exit" || a == "--host")
        && matches!(
            case,
            "shop-review:mobile"
                | "shop-review:bench"
                | "shop-review:race"
                | "shop-review:motion"
                | "shop-review:motion-reduced"
        )
    {
        app.init_resource::<ShopReview>()
            .add_systems(
                PostUpdate,
                (setup_fixture, observe)
                    .chain()
                    .after(UiSystems::PostLayout),
            )
            .add_systems(
                FixedUpdate,
                arrange_race.after(SimSet::Input).before(SimSet::Movement),
            );
        if matches!(case,"shop-review:mobile"|"shop-review:bench"|"shop-review:race")
            && std::env::var("EISPLANET_E191_COZY_SHOP_CAPTURE").as_deref()==Ok("1") {
            app.add_systems(PostUpdate,cozy_shop_witness.after(UiSystems::PostLayout));
        }
    }
}

fn setup_fixture(world: &mut World) {
    let c = world.resource::<Capture>();
    if c.frames < 30
        || world.resource::<ShopReview>().ready
        || *world.resource::<State<GameState>>().get() != GameState::Playing
        || *world.resource::<Role>() != Role::Solo
    {
        return;
    }
    let case = c.case.clone();
    // Never adjust an ongoing or loaded game. The driver additionally redirects
    // LOCALAPPDATA to a new run directory and never invokes the save command.
    let ledger = world.resource::<Ledger>();
    let stock = world.resource::<Inventory>();
    if ledger.money != 0.
        || ledger.earned != 0.
        || stock.tools.len() != 1
        || !stock.tools.contains("atem")
    {
        return;
    }
    let id = world.resource::<LocalPlayer>().0;
    let base = world.resource::<HomeBase>().clone();
    if !base.enabled {
        return;
    }
    let values = world.resource::<Balancing>();
    let budget = if case.ends_with(":race") {
        values.werkzeuge["feuerzeug"].preis
    } else {
        values.werkzeuge["feuerstock"].preis
    };
    world.resource_mut::<Ledger>().money = budget;
    if case.ends_with(":bench") {
        let c = base.workbench_center();
        let pos = base.point(DVec3::new(
            c.x,
            base.spec.deck_height_m,
            c.y - base.spec.bench_depth_m * 0.5 - 0.8,
        ));
        let mut pose = PlayerPose {
            pos,
            look: base.back(),
        };
        if let Some(p) = world.resource_mut::<Players>().get_mut(id) {
            p.pose = pose;
            base.reset_player(p);
            pose = p.pose;
        }
        snap_fixture_pose(world, pose);
    } else if case.ends_with(":race") {
        // Connected synthetic actor for the real authority transaction; this
        // is not a network or second-machine test.
        let pose = base.spawn(
            world.resource::<crate::planet::grid::PlanetGrid>(),
            world.resource::<Players>(),
            PlayerId::GUEST,
        );
        world.resource_mut::<Players>().join(PlayerId::GUEST, pose);
    }
    if case.starts_with("shop-review:motion") {
        world
            .resource_mut::<crate::preferences::Preferences>()
            .reduced_motion = case.ends_with("-reduced");
    }
    world.resource_mut::<ShopReview>().ready = true;
    info!("REVIEW SHOP fixture-ready case={case} budget={budget:.5}");
}

fn arrange_race(
    c: Res<Capture>,
    role: Res<Role>,
    local: Res<LocalPlayer>,
    mut fixture: ResMut<ShopReview>,
    mut actions: ResMut<TickActions>,
    players: Res<Players>,
    mut ledger: ResMut<Ledger>,
) {
    if !matches!(
        c.case.as_str(),
        "shop-review:race" | "shop-review:motion" | "shop-review:motion-reduced"
    ) || !fixture.ready
        || fixture.raced
        || *role != Role::Solo
    {
        return;
    }
    let Some(i) = actions.0.iter().position(|a| a.player == local.0 && matches!(&a.kind, ActionKind::Buy {item,..} if item.category == Category::Werkzeug && item.key == "feuerstock")) else { return; };
    if c.case.starts_with("shop-review:motion") {
        // Test a quote that became unaffordable after the native click. The
        // actual authoritative shop logic, not the fixture, writes the rejection.
        ledger.money = 0.;
        fixture.raced = true;
        info!("REVIEW MOTION fixture spent budget before actual host validation");
        return;
    }
    let Some(guest) = players.get(PlayerId::GUEST) else {
        return;
    };
    // Deterministic authority ordering for a stale affordable quote: the
    // competing request reaches the same tick before the actual mouse Buy.
    // Neither receipt nor resulting account/inventory is fabricated.
    actions.0.insert(
        i,
        Action {
            player: PlayerId::GUEST,
            seq: 1,
            kind: ActionKind::Buy {
                item: ItemKey {
                    category: Category::Werkzeug,
                    key: "feuerzeug".into(),
                },
                at: guest.pose.pos,
            },
        },
    );
    fixture.raced = true;
    info!("REVIEW SHOP synthetic competing action inserted before real local purchase");
}

#[derive(bevy::ecs::system::SystemParam)]
struct MotionProbe<'w, 's> {
    icons: Query<
        'w,
        's,
        (
            &'static crate::menu::icon_motion::IconMotionAnchor,
            &'static UiTransform,
            &'static ComputedNode,
            &'static Outline,
            &'static UiGlobalTransform,
        ),
    >,
    hover: Query<
        'w,
        's,
        (&'static WidgetKey, &'static Hovered, &'static ComputedNode),
        With<crate::menu::theme::StyledButton>,
    >,
    real: Res<'w, Time<Real>>,
}

fn observe(
    mut c: ResMut<Capture>,
    mut fixture: ResMut<ShopReview>,
    mode: Res<InputMode>,
    origin: Res<ShopOrigin>,
    mut ledger: ResMut<Ledger>,
    values: Res<Balancing>,
    inventory: Res<Inventory>,
    feedback: Res<PurchaseFeedback>,
    local: Res<LocalPlayer>,
    focus: Res<InputFocus>,
    lines: Res<HudLines>,
    players: Res<Players>,
    widgets: Query<(
        &WidgetKey,
        &ComputedNode,
        &UiGlobalTransform,
        Option<&CalculatedClip>,
        Has<InteractionDisabled>,
    )>,
    areas: Query<(&ComputedNode, &UiGlobalTransform, &ScrollPosition), With<ScrollArea>>,
    probe: MotionProbe,
) {
    if !fixture.ready {
        return;
    }
    if c.case.starts_with("shop-review:motion") {
        // Allow the rejected purchase and its warning to settle before restoring
        // the fixture's test budget. No actual user save is loaded or written.
        if fixture.raced
            && !fixture.restored
            && feedback.0.get(&local.0).is_some_and(|r| r.reason.is_some())
        {
            let since = fixture
                .rejected_at
                .get_or_insert_with(std::time::Instant::now);
            if since.elapsed().as_secs_f64() > 1.65 {
                ledger.money = values.werkzeuge["feuerstock"].preis;
                fixture.restored = true;
                info!("REVIEW MOTION fixture restored test budget after real rejection");
            }
        }
        if *mode == InputMode::Shop {
            if let Some((_, transform, layout, outline, global)) = probe
                .icons
                .iter()
                .find(|(anchor, ..)| anchor.0.iter().any(|key| key == "shop:tool:feuerstock"))
            {
                let f = focus
                    .get()
                    .and_then(|e| widgets.get(e).ok())
                    .map_or("-", |w| w.0.0.as_str());
                let mouse = probe
                    .hover
                    .iter()
                    .find(|(_, over, node)| over.get() && node.size().min_element() > 0.)
                    .map_or("-", |(k, ..)| k.0.as_str());
                let pos = global.affine().translation;
                info!(
                    "REVIEW MOTION state frame={} time={:.4} focus={f} hover={mouse} scale={:.4} lift={:?} layout={:.2}x{:.2} center={:.2},{:.2} outline={:?}",
                    c.frames,
                    probe.real.elapsed_secs_f64(),
                    transform.scale.x,
                    transform.translation.y,
                    layout.size().x,
                    layout.size().y,
                    pos.x,
                    pos.y,
                    outline.color
                );
            }
        }
    }
    // Driver requests early termination once the final state is visible. The
    // ordinary bounded capture timeout still works without this marker.
    if c.path.with_extension("finish").is_file() && c.target_frames > c.frames + 20 {
        c.target_frames = c.frames + 20;
    }
    if c.frames % 10 != 0 {
        return;
    }
    let focused = focus
        .get()
        .and_then(|e| widgets.get(e).ok())
        .map_or("-", |w| w.0.0.as_str());
    let near = lines.0.get("homebase").is_some_and(|s| s.starts_with("F "));
    let tool = players.get(local.0).map_or("-", |p| p.tool.as_str());
    let receipt = feedback.0.get(&local.0);
    let partner = feedback.0.get(&PlayerId::GUEST);
    info!(
        "REVIEW SHOP state frame={} mode={:?} origin={:?} budget={:.5} firestock={} firezeug={} equipped={tool} near={near} focus={focused} local_seq={} local_ok={} guest_ok={}",
        c.frames,
        *mode,
        *origin,
        ledger.money,
        inventory.tools.contains("feuerstock"),
        inventory.tools.contains("feuerzeug"),
        receipt.map_or(0, |r| r.seq),
        receipt.is_some_and(|r| r.reason.is_none()),
        partner.is_some_and(|r| r.reason.is_none())
    );
    if let Some(r) = receipt {
        info!(
            "REVIEW SHOP receipt seq={} kind={:?} reason={:?}",
            r.seq, r.kind, r.reason
        );
    }
    if *mode != InputMode::Shop {
        return;
    }
    // Coordinates are physical client pixels from actual Bevy UI layout; an
    // offscreen/clipped center is not a legal click target.
    for (node, transform, position) in &areas {
        if node.size().x > 5. && node.size().y > 5. {
            let p = transform.affine().translation;
            info!(
                "REVIEW SHOP area frame={} x={:.0} y={:.0} scroll={:.2} height={:.0}",
                c.frames,
                p.x,
                p.y,
                position.y,
                node.size().y
            );
        }
    }
    for (key, node, transform, clip, disabled) in &widgets {
        if !key.0.starts_with("shop") || node.size().x < 5. || node.size().y < 5. {
            continue;
        }
        let p = transform.affine().translation;
        if clip.is_some_and(|clip| !clip.contains_point(p)) {
            continue;
        }
        info!(
            "REVIEW SHOP hit frame={} key={} x={:.0} y={:.0} disabled={disabled}",
            c.frames, key.0, p.x, p.y
        );
    }
}

// E191: match the real sequence screenshot request frame (every 24 frames
// in review_ui::capture) to native, post-layout semantic glyph witnesses.
// The external isolated HWND driver holds the same actual state until two
// consecutive identical witnesses and validates the original PNG pixels.
// This neither paints UI nor synthesizes a purchase or a screenshot.
#[derive(Clone, Debug)]
struct ShopAnchor {
    entity: Entity,
    camera: Entity,
    parent: Option<Entity>,
    rect: [u32;4],
    disabled: bool,
}
#[derive(bevy::ecs::system::SystemParam)]
struct CozyShopProbe<'w,'s> {
    names: Query<'w,'s,(Entity,&'static Name)>,
    parents: Query<'w,'s,&'static ChildOf>,
    keys: Query<'w,'s,(&'static WidgetKey,Has<InteractionDisabled>)>,
    labels: Query<'w,'s,(Entity,&'static Text,&'static TextColor,&'static ComputedNode,
        &'static UiGlobalTransform,&'static InheritedVisibility,&'static ComputedUiTargetCamera,
        &'static ComputedUiRenderTargetInfo,&'static TextLayoutInfo,Option<&'static CalculatedClip>)>,
    cameras: Query<'w,'s,(&'static Camera,&'static RenderTarget)>,
    primary: Query<'w,'s,Entity,With<PrimaryWindow>>,
    scroll: Query<'w,'s,(Entity,&'static ScrollPosition),With<ScrollArea>>,
}
fn cozy_shop_bounds(size:UVec2)->Option<[f32;4]> {
    if !matches!((size.x,size.y),(1280,720)|(2560,1080)) {return None;}
    let left=size.x as f32*0.5-540.; let top=size.y as f32*0.5-340.;
    Some([left+48.,top+24.,left+1036.,top+659.])
}
fn displayed_balance_matches(text:&str,balance:f64)->bool {
    // Same floor precision as the actual current quote/account display;
    // parse the visible German numeric caption, not an assumed fixture price.
    let text=text.trim();
    if text.is_empty() || !text.chars().all(|c|c.is_ascii_digit()||c==','||c=='.') || !text.contains(',') {return false;}
    let Ok(shown)=text.replace('.',"").replace(',',".").parse::<f64>() else {return false;};
    let precision=if balance<0.01{10000.}else{100.};
    let expected=(balance*precision+1e-8).floor()/precision;
    shown.is_finite() && balance.is_finite() && (shown-expected).abs()<0.0000001
}
impl CozyShopProbe<'_, '_> {
    fn under(&self,mut entity:Entity,root:Entity)->bool {
        for _ in 0..32 {if entity==root{return true;} let Ok(parent)=self.parents.get(entity)else{return false;};entity=parent.parent();}false
    }
    fn owner(&self,mut entity:Entity,root:Entity)->Option<(&str,bool)> {
        for _ in 0..24 {if entity==root{return None;}if let Ok((k,disabled))=self.keys.get(entity){return Some((k.0.as_str(),disabled));}entity=self.parents.get(entity).ok()?.parent();}None
    }
    fn anchor(&self,root:Entity,size:UVec2,required_camera:Option<Entity>,
        text_matches:impl Fn(&str)->bool,owner_matches:impl Fn(Option<&str>)->bool,
        parent:Option<Entity>)->Option<ShopAnchor> {
        let allowed=cozy_shop_bounds(size)?;let primary=self.primary.single().ok()?;
        let mut found=None;
        for (entity,text,color,node,transform,visible,target,info,layout,clip) in &self.labels {
            if !text_matches(text.0.trim()) || !self.under(entity,root) || !visible.get() || node.is_empty()
                || !node.size().is_finite() || color.0.alpha()<=0.1 || layout.glyphs.is_empty()
                || info.physical_size()!=size {continue;}
            let immediate=self.parents.get(entity).ok().map(|p|p.parent());
            if parent.is_some() && immediate!=parent {continue;}
            let owner=self.owner(entity,root);
            if !owner_matches(owner.map(|o|o.0)){continue;}
            let Some(camera)=target.get()else{continue;};
            if required_camera.is_some_and(|c|c!=camera){continue;}
            let Ok((cam,rt))=self.cameras.get(camera)else{continue;};
            if !cam.is_active || cam.viewport.is_some() || !(matches!(rt,RenderTarget::Window(WindowRef::Primary))
                || matches!(rt,RenderTarget::Window(WindowRef::Entity(e)) if *e==primary)){continue;}
            let mut min=Vec2::splat(f32::INFINITY);let mut max=Vec2::splat(f32::NEG_INFINITY);let mut valid=true;
            let affine=transform.affine();
            for glyph in &layout.glyphs {
                let half=glyph.atlas_info.rect.size()*0.5;let at=node.content_box().min+glyph.position;
                for d in [Vec2::new(-half.x,-half.y),Vec2::new(half.x,-half.y),Vec2::new(-half.x,half.y),Vec2::new(half.x,half.y)] {
                    let p=affine.transform_point2(at+d);
                    if !p.is_finite()||p.x<allowed[0]||p.y<allowed[1]||p.x>=allowed[2]||p.y>=allowed[3]
                        ||clip.is_some_and(|c|!c.contains_point(p)){valid=false;break;}
                    min=min.min(p);max=max.max(p);
                }
                if !valid{break;}
            }
            if !valid || !min.is_finite() || !max.is_finite(){continue;}
            let rect=[(min.x.floor()-3.) as u32,(min.y.floor()-3.) as u32,(max.x.ceil()+3.) as u32,(max.y.ceil()+3.) as u32];
            if (rect[0] as f32)<allowed[0]||(rect[1] as f32)<allowed[1]||(rect[2] as f32)>allowed[2]||(rect[3] as f32)>allowed[3]||rect[2]<=rect[0]||rect[3]<=rect[1]{continue;}
            if found.is_some(){return None;}
            found=Some(ShopAnchor{entity,camera,parent:immediate,rect,disabled:owner.is_some_and(|o|o.1)});
        }
        found
    }
}
fn cozy_shop_witness(c:Res<Capture>,fixture:Res<ShopReview>,mode:Res<InputMode>,origin:Res<ShopOrigin>,
    ledger:Res<Ledger>,inventory:Res<Inventory>,feedback:Res<PurchaseFeedback>,local:Res<LocalPlayer>,
    players:Res<Players>,probe:CozyShopProbe) {
    if !fixture.ready || *mode!=InputMode::Shop || c.requested || c.sequence.is_none()||c.frames<40||c.frames%24!=0
        || crate::test_world::active().mode()!=crate::test_world::Mode::Review{return;}
    let (w,h)=super::size();let size=UVec2::new(w,h);if cozy_shop_bounds(size).is_none(){return;}
    let mut roots=probe.names.iter().filter(|(_,name)|name.as_str()=="Shop").map(|(e,_)|e);
    let Some(root)=roots.next()else{return;};if roots.next().is_some(){return;}
    let mut areas=probe.scroll.iter().filter(|(e,_)|probe.under(*e,root));
    let Some((_,scroll))=areas.next()else{return;};if areas.next().is_some(){return;}
    let title=if *origin==ShopOrigin::Workbench{"Werkbank"}else{"Ausrüstung"};
    let origin_text=if *origin==ShopOrigin::Workbench{"STATION / WERKBANK"}else{"MISSION / MOBILER KATALOG"};
    let no_key=|k:Option<&str>|k.is_none();
    let Some(title)=probe.anchor(root,size,None,|t|t==title,no_key,None)else{return;};
    let cam=Some(title.camera);
    let Some(overline)=probe.anchor(root,size,cam,|t|t==origin_text,no_key,None)else{return;};
    let Some(account)=probe.anchor(root,size,cam,|t|t=="TEAMKONTO",no_key,None)else{return;};
    let Some(account_parent)=account.parent else{return;};
    let Some(money)=probe.anchor(root,size,cam,|t|displayed_balance_matches(t,ledger.money),no_key,Some(account_parent))else{return;};
    let Some(close)=probe.anchor(root,size,cam,|t|t=="Schließen [B / Esc]",|k|k==Some("shop:Close"),None)else{return;};
    let Some(tools)=probe.anchor(root,size,cam,|t|t=="Werkzeuge",|k|k==Some("shop:Tab(Werkzeuge)"),None)else{return;};
    let Some(gear)=probe.anchor(root,size,cam,|t|t=="Ausrüstung",|k|k==Some("shop:Tab(Ausruestung)"),None)else{return;};
    let mut anchors=vec![("title",title,"title"),("origin",overline,"paper"),("account",account,"paper"),("money",money,"paper"),
        ("close",close,"action"),("tools",tools,"action"),("gear",gear,"action")];
    for (alias,key,card) in [("stock","shop:tool:feuerstock",crate::balancing::catalog::display_name("feuerstock")),
        ("lighter","shop:tool:feuerzeug",crate::balancing::catalog::display_name("feuerzeug")),
        ("jet","jetpack","Jetpack · Teamausrüstung".to_owned())] {
        let matches=|k:Option<&str>|k.is_some_and(|k|if alias=="jet"{k.starts_with("shop-entry:")&&k.contains(key)}else{k==key});
        let Some(button)=probe.anchor(root,size,cam,|t|matches!(t,"Kaufen  >"|"Ausgerüstet"|"Ausrüsten"),matches,None)else{continue;};
        let Some(label)=probe.anchor(root,size,cam,|t|t==card,no_key,None)else{continue;};
        let style=if button.disabled{"disabled"}else{"action"};
        anchors.push((alias,button,style));
        anchors.push((match alias{"stock"=>"stock-card","lighter"=>"lighter-card",_=>"jet-card"},label,"card"));
    }
    if anchors.len()<9{return;}
    let receipt=feedback.0.get(&local.0);let partner=feedback.0.get(&PlayerId::GUEST);
    let tool=players.get(local.0).map_or("-",|p|p.tool.as_str());
    // Semantic token includes actual authority data and scroll; stable IDs
    // and exact physical rectangles are checked across consecutive request
    // frames in the isolated external reviewer. No private text dumped.
    let regions=anchors.iter().map(|(name,a,style)|format!("{name}@{},{},{},{},{},{}",a.entity.to_bits(),a.rect[0],a.rect[1],a.rect[2],a.rect[3],style)).collect::<Vec<_>>().join("|");
    info!("REVIEW COZY SHOP witness frame={} size={}x{} state={:?},{:.5},{},{},{},{},{},{},{:.2} regions={regions}",
        c.frames,w,h,*origin,ledger.money,inventory.tools.contains("feuerstock"),inventory.tools.contains("feuerzeug"),tool,
        receipt.map_or(0,|r|r.seq),receipt.is_some_and(|r|r.reason.is_none()),partner.is_some_and(|r|r.reason.is_none()),scroll.0.y);
}

#[cfg(test)]
mod cozy_review_tests {
    use super::*;
    #[test]
    fn e191_cozy_shop_capture_size_and_live_balance_caption_are_bounded() {
        assert_eq!(cozy_shop_bounds(UVec2::new(1280,720)),Some([148.,44.,1136.,679.]));
        assert_eq!(cozy_shop_bounds(UVec2::new(2560,1080)),Some([788.,224.,1776.,859.]));
        assert!(cozy_shop_bounds(UVec2::new(1920,1080)).is_none());
        assert!(displayed_balance_matches("0,30",0.3));
        assert!(displayed_balance_matches("0,00",0.));
        assert!(displayed_balance_matches("0,0001",0.00019));
        assert!(!displayed_balance_matches("0,31",0.3));
        assert!(!displayed_balance_matches("TEAMKONTO",0.3));
    }
}
