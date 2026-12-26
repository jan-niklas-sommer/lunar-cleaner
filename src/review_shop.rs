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
    input_focus::InputFocus,
    math::DVec3,
    picking::hover::Hovered,
    prelude::*,
    ui::{CalculatedClip, InteractionDisabled, UiGlobalTransform, UiSystems},
    ui_widgets::ScrollArea,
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
