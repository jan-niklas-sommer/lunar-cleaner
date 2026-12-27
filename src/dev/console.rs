//! E115: local, marked sandbox only. Commands are never an ActionKind wire variant.
use crate::{
    automation::robots::Robots,
    balancing::{
        Balancing,
        strata::{ToolFamily, WorldSeed},
    },
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::{CameraMode, InputMode},
    net::sync::{NetRequests, NetStatus},
    planet::{
        grid::PlanetGrid,
        ice::IceWorld,
        surface_query::{DepthSurface, support_radius},
    },
    player::{controller::LocalBody, jetpack::Jetpacks, locomotion::WalkInputs},
    session::{
        self, GameState, LocalPlayer, Outbox, Players, Role, RoundInfo, SimSet, SnapshotEpoch,
        TickHits, types::*,
    },
    supply::placement::{Buildings, surface_distance},
    test_world::{self, Mode},
    tools::{thermal::ThermalHit, use_tool::travel},
    vehicles::{
        fleet::{Fleet, VehicleKind},
        terrain_contact::{ContactSurface, VolumeContact},
    },
};
use bevy::{
    input::{ButtonState, keyboard::KeyboardInput},
    math::DVec3,
    prelude::*,
};

const ENABLE: &str = "EISPLANET_DEV_CONSOLE";
const STARTUP: &str = "EISPLANET_DEV_SCENARIO";
const HELP: &str = "TESTWELT / LOCAL DEV   F11    |    help\nseed <u64>  |  scenario start|fleet|near-free <u64>\nstatus  |  teleport <hex>  |  save <name>  |  weather";
const MAX_LINE: usize = 96;
const FLEET: [VehicleKind; 3] = [
    VehicleKind::GKlasse,
    VehicleKind::Unimog,
    VehicleKind::Cessna,
];
const REVIEW_RADIUS: f32 = 12.;
const PREP_LIMIT_TICKS: u16 = 20;
// Synthetic environmental heat on a tiny 12m scenario only, never a tool stat.
const REVIEW_HEAT: u64 = 10_000_000_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Scenario {
    Start,
    Fleet,
    NearFree,
}
#[derive(Clone, PartialEq, Eq, Debug)]
enum Command {
    Help,
    Status,
    Weather,
    New(Scenario, u64),
    Teleport(HexId),
    Save(String),
}
fn token_u64(s: &str) -> Option<u64> {
    (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        .then(|| s.parse().ok())
        .flatten()
}
fn parse(line: &str) -> Result<Command, String> {
    if line.len() > MAX_LINE || !line.is_ascii() {
        return Err("Invalid command length or character".into());
    }
    let parts: Vec<_> = line.split_ascii_whitespace().collect();
    let number = |s: &str| token_u64(s).ok_or_else(|| "Unsigned integer required".to_owned());
    Ok(match parts.as_slice() {
        ["help"] => Command::Help,
        ["status"] => Command::Status,
        ["weather"] => Command::Weather,
        ["seed", s] => Command::New(Scenario::Start, number(s)?),
        ["scenario", name, s] => Command::New(
            match *name {
                "start" => Scenario::Start,
                "fleet" => Scenario::Fleet,
                "near-free" => Scenario::NearFree,
                _ => return Err("Unknown scenario".into()),
            },
            number(s)?,
        ),
        ["teleport", h] => Command::Teleport(HexId(
            u32::try_from(number(h)?).map_err(|_| "Hex overflow")?,
        )),
        ["save", name]
            if !name.is_empty()
                && name.len() <= 32
                && name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') =>
        {
            Command::Save((*name).to_owned())
        }
        _ => return Err("Unknown command or invalid arguments (help)".into()),
    })
}

fn permit(
    explicit: bool,
    mode: Mode,
    role: Role,
    player: PlayerId,
    status: &NetStatus,
    requests_empty: bool,
) -> bool {
    explicit
        && mode == Mode::Sandbox
        && role == Role::Solo
        && player == PlayerId::HOST
        && *status == NetStatus::Offline
        && requests_empty
}
fn explicit() -> bool {
    std::env::var(ENABLE).is_ok_and(|s| s == "1")
}
fn permitted(world: &World) -> bool {
    let c = test_world::for_world(world);
    let Some(status) = world.get_resource::<NetStatus>() else {
        return false;
    };
    let Some(role) = world.get_resource::<Role>() else {
        return false;
    };
    let Some(local) = world.get_resource::<LocalPlayer>() else {
        return false;
    };
    // A fake ECS context is insufficient: E234 must have bootstrapped and
    // leased the actual isolated path before any command can execute.
    test_world::active().mode() == Mode::Sandbox
        && c.root().is_some()
        && c.data_root() == test_world::active().data_root()
        && !test_world::official_progress_allowed(world)
        && permit(
            explicit(),
            c.mode(),
            *role,
            local.0,
            status,
            world
                .get_resource::<NetRequests>()
                .is_some_and(|r| r.0.is_empty()),
        )
}
#[derive(Resource, Default)]
struct Console {
    open: bool,
    line: String,
    output: String,
    pending: Option<String>,
    setup: Option<Setup>,
}
struct Setup {
    kind: Scenario,
    epoch: u64,
    step: usize,
    waiting: u16,
}

#[derive(Component)]
struct Panel;
#[derive(Component)]
struct ConsoleText;

pub fn install(app: &mut App) {
    if !cfg!(all(feature = "dev", debug_assertions)) || !permitted(app.world()) {
        return;
    }
    let startup = std::env::var(STARTUP).ok();
    app.insert_resource(Console {
        pending: startup,
        output: HELP.into(),
        ..default()
    })
    .add_systems(Update, (keyboard, dispatch, draw).chain())
    .add_systems(
        FixedUpdate,
        fixture_step
            .after(SimSet::Tools)
            .before(SimSet::Thaw)
            .run_if(in_state(GameState::Playing)),
    )
    .add_systems(Startup, panel);
}
fn panel(mut commands: Commands) {
    commands
        .spawn((
            Panel,
            GlobalZIndex(2200),
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                top: px(20.),
                left: px(20.),
                width: percent(92.),
                padding: UiRect::all(px(14.)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.025, 0.06, 0.08, 0.94)),
        ))
        .with_children(|c| {
            c.spawn((
                ConsoleText,
                Text::new("LOCAL DEV / SANDBOX"),
                TextFont::from_font_size(17.),
                TextColor(Color::srgb(0.84, 0.98, 0.91)),
            ));
        });
}
fn keyboard(
    mut events: MessageReader<KeyboardInput>,
    mut c: ResMut<Console>,
    mut input: ResMut<InputMode>,
    state: Res<State<GameState>>,
    role: Res<Role>,
    status: Res<NetStatus>,
    requests: Res<NetRequests>,
) {
    if *role != Role::Solo || *status != NetStatus::Offline || !requests.0.is_empty() {
        events.clear();
        return;
    }
    for event in events.read() {
        if event.state != ButtonState::Pressed {
            continue;
        }
        if event.key_code == KeyCode::F11 && !event.repeat {
            if c.setup.is_some() {
                continue;
            }
            if *state.get() == GameState::Playing && *input == InputMode::Play {
                c.open = true;
                *input = InputMode::Loading;
            } else if c.open && *input == InputMode::Loading {
                c.open = false;
                *input = InputMode::Play;
            }
        } else if c.open && c.setup.is_none() {
            if event.key_code == KeyCode::Backspace {
                c.line.pop();
            } else if event.key_code == KeyCode::Enter && !event.repeat {
                if c.pending.is_none() {
                    c.pending = Some(std::mem::take(&mut c.line));
                }
            } else if let Some(t) = &event.text {
                for ch in t.chars().filter(|ch| ch.is_ascii_graphic() || *ch == ' ') {
                    if c.line.len() < MAX_LINE {
                        c.line.push(ch);
                    }
                }
            }
        }
    }
}
fn draw(
    c: Res<Console>,
    mut root: Query<&mut Visibility, With<Panel>>,
    mut text: Query<&mut Text, With<ConsoleText>>,
) {
    if let Ok(mut root) = root.single_mut() {
        *root = if c.open || c.setup.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
    if c.is_changed() {
        if let Ok(mut txt) = text.single_mut() {
            **txt = format!(
                "LOCAL DEV / TESTWELT (solo only)\n{}\n> {}_",
                c.output, c.line
            );
        }
    }
}
fn dispatch(world: &mut World) {
    if !permitted(world) {
        let open = world.resource::<Console>().open;
        let local_offline = *world.resource::<Role>() == Role::Solo
            && *world.resource::<NetStatus>() == NetStatus::Offline
            && world.resource::<NetRequests>().0.is_empty();
        let mut c = world.resource_mut::<Console>();
        c.open = false;
        c.pending = None;
        c.setup = None;
        if local_offline && open && *world.resource::<InputMode>() == InputMode::Loading {
            *world.resource_mut::<InputMode>() = InputMode::Play;
        }
        return;
    }
    let line = world.resource_mut::<Console>().pending.take();
    if let Some(line) = line {
        let result = parse(&line).and_then(|cmd| execute(world, cmd));
        let out = result.unwrap_or_else(|e| format!("Rejected: {e}"));
        info!("E115_DEV {out}");
        world.resource_mut::<Console>().output = out;
    }
}
fn execute(world: &mut World, command: Command) -> Result<String, String> {
    // All entry points call through the same gate, including startup commands.
    if !permitted(world) || world.resource::<Console>().setup.is_some() {
        return Err("Local sandbox console unavailable or busy".into());
    }
    match command {
        Command::Help => Ok(HELP.into()),
        Command::Weather => {
            Err("E127 has no production weather authority yet; no synthetic weather state".into())
        }
        Command::New(kind, seed) => {
            let (mut b, strata) = Balancing::load_bundle(crate::balancing::PATH)?;
            let mut s = strata.ok_or("Missing volume profile")?;
            if kind == Scenario::NearFree {
                // A deliberately tiny real-volume review world, never a scaled
                // approximation of the normal planet or global expensive edit.
                b.welt.radius_m = REVIEW_RADIUS;
                b.welt.hex_ziel_m2 = 200.;
                s.relief.start_korridor_radius_m = 1.;
                s.relief.start_uebergang_m = 2.;
            }
            if kind == Scenario::Fleet {
                // Start funding is part of this explicitly new frozen test
                // scenario, not a forged Ledger/earned receipt. Buys still pay.
                b.wirtschaft.startgeld = test_world::SANDBOX_START_MONEY;
            }
            b.validate()?;
            let profile = s.freeze(WorldSeed(seed), &b.welt)?;
            session::begin_volume_session(world, Role::Solo, PlayerId::HOST, b, profile)?;
            let epoch = world.resource::<SnapshotEpoch>().0;
            let mut c = world.resource_mut::<Console>();
            c.open = true;
            if kind != Scenario::Start {
                c.setup = Some(Setup {
                    kind,
                    epoch,
                    step: 0,
                    waiting: 0,
                });
            }
            *world.resource_mut::<InputMode>() = InputMode::Loading;
            Ok(format!(
                "New isolated {kind:?} seed={seed}; preparing. F11 to close when ready."
            ))
        }
        Command::Status => status(world),
        Command::Teleport(hex) => {
            require_playing(world)?;
            let grid = world.resource::<PlanetGrid>();
            if hex.0 as usize >= grid.len() {
                return Err("Hex outside current grid".into());
            }
            let dir = grid.center(hex);
            teleport(world, dir)?;
            Ok(format!("Teleported to safe terrain of hex {}", hex.0))
        }
        Command::Save(name) => {
            require_playing(world)?;
            let ctx = test_world::for_world(world);
            let path = ctx
                .root()
                .ok_or("Missing test root")?
                .join(format!("e115-{name}.eis"));
            ctx.check_save_path(&path, true)?;
            if path.exists() {
                return Err("Test file already exists; choose a different name".into());
            }
            crate::save::save(world, &path)?;
            Ok(format!("Saved marked test stand: e115-{name}.eis"))
        }
    }
}
fn require_playing(world: &World) -> Result<(), String> {
    if *world.resource::<State<GameState>>().get() != GameState::Playing {
        Err("Start a local round first".into())
    } else {
        Ok(())
    }
}
fn status(world: &World) -> Result<String, String> {
    require_playing(world)?;
    let ice = world.resource::<IceWorld>();
    let grid = world.resource::<PlanetGrid>();
    let fleet = world.resource::<Fleet>();
    let money = world.resource::<Ledger>().money;
    let seed = world.resource::<RoundInfo>().seed;
    Ok(format!(
        "Seed {seed} | real progress {:.1}% | {}/{} fields | {} vehicles | money {:.2}",
        ice.total_progress() * 100.,
        ice.completed_count(),
        grid.len(),
        fleet.all.len(),
        money
    ))
}

/// Only safe existing terrain support, no position supplied by a network
/// player or unvalidated metre coordinate. Reserved station objects and
/// other actors are excluded; cannot move a seated driver or running flight.
fn teleport(world: &mut World, dir: DVec3) -> Result<(), String> {
    if !permitted(world) {
        return Err("Not local developer authority".into());
    }
    let player = world
        .resource::<Players>()
        .get(PlayerId::HOST)
        .ok_or("No local player")?;
    if !player.connected || player.vehicle.is_some() {
        return Err("Leave vehicle first".into());
    }
    let grid = world.resource::<PlanetGrid>();
    let ice = world.resource::<IceWorld>();
    let values = world.resource::<Balancing>();
    let volume = ice.volume().ok_or("Volume terrain required")?;
    let dir = dir.try_normalize().ok_or("Invalid direction")?;
    let base = world.resource::<HomeBase>();
    if base.reserves_surface(dir, 2.) {
        return Err("Reserved HomeBase surface".into());
    }
    let contact = VolumeContact::new(grid, Some(ice)).ok_or("Missing terrain")?;
    let sample = contact.sample(dir).ok_or("Missing sample")?;
    if sample
        .water_radius_m
        .is_some_and(|w| w - sample.terrain_radius_m > 0.04)
    {
        return Err("Submerged target".into());
    }
    let terrain = DepthSurface::new(grid, volume);
    let pos = dir
        * support_radius(&terrain, dir, values.homebase.collision_radius_m)
            .map_err(|e| format!("No support: {e:?}"))?;
    let r = grid.radius();
    let blocked = world
        .resource::<Fleet>()
        .all
        .values()
        .any(|v| surface_distance(v.pos.normalize(), dir, r) < v.kind.hull_radius_m() + 2.)
        || world
            .resource::<Buildings>()
            .all
            .values()
            .any(|b| surface_distance(b.pos.normalize(), dir, r) < 6.)
        || world
            .resource::<Robots>()
            .all
            .values()
            .any(|b| surface_distance(b.pos.normalize(), dir, r) < 6.)
        || world
            .resource::<Players>()
            .0
            .iter()
            .any(|p| p.id != PlayerId::HOST && p.connected && p.pose.pos.distance(pos) < 2.);
    if blocked {
        return Err("Target obstructed".into());
    }
    let pose = PlayerPose {
        pos,
        look: dir.any_orthonormal_vector(),
    };
    let mut players = world.resource_mut::<Players>();
    let p = players.get_mut(PlayerId::HOST).ok_or("No local player")?;
    p.pose = pose;
    p.motion.reset();
    p.using_tool = false;
    p.aim = pose.look;
    p.aim_from = pos;
    world.resource_mut::<WalkInputs>().remove(PlayerId::HOST);
    world.resource_mut::<Jetpacks>().stop_player(PlayerId::HOST);
    let epoch = world.resource::<SnapshotEpoch>().0;
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    *world.resource_mut::<CameraMode>() = CameraMode::Walk;
    Ok(())
}
/// Frozen 12-field seed-dependent compact review geometry. All fields but
/// the one opposite the starting anchor are filled by genuine E97 offers.
fn near_free_plan(grid: &PlanetGrid, anchor: DVec3) -> Vec<(DVec3, f64)> {
    let keep = grid.hex_at(-anchor);
    grid.ids()
        .filter(|&h| h != keep)
        .map(|h| {
            let center = grid.center(h);
            let radius = grid
                .corners(h)
                .iter()
                .map(|d| d.distance(center) * grid.radius())
                .fold(0., f64::max)
                + 0.05;
            (center, radius)
        })
        .collect()
}
pub(super) fn fixture_step(world: &mut World) {
    let Some(mut setup) = world.resource_mut::<Console>().setup.take() else {
        return;
    };
    if !permitted(world) || setup.epoch != world.resource::<SnapshotEpoch>().0 {
        world.resource_mut::<Console>().output =
            "Setup stopped on authorization/world change".into();
        return;
    }
    let result: Result<bool, String> = match setup.kind {
        Scenario::Start => Ok(true),
        Scenario::Fleet => fleet_step(world, &mut setup),
        Scenario::NearFree => near_free_step(world, &mut setup),
    };
    match result {
        Ok(false) => world.resource_mut::<Console>().setup = Some(setup),
        Ok(true) => {
            let evidence = status(world).unwrap_or_else(|e| e);
            info!("E115_DEV_READY {evidence}");
            world.resource_mut::<Console>().output = evidence;
        }
        Err(e) => {
            error!("E115_DEV_SETUP_FAILED {e}");
            world.resource_mut::<Console>().output = format!("Setup incomplete: {e}");
        }
    }
}
fn fleet_step(world: &mut World, setup: &mut Setup) -> Result<bool, String> {
    if setup.step >= FLEET.len() {
        return Ok(true);
    }
    let kind = FLEET[setup.step];
    if world
        .resource::<Fleet>()
        .all
        .values()
        .any(|v| v.kind == kind)
    {
        setup.step += 1;
        setup.waiting = 0;
        return Ok(setup.step == FLEET.len());
    }
    if setup.waiting > 0 {
        setup.waiting += 1;
        if setup.waiting > PREP_LIMIT_TICKS {
            return Err(format!(
                "Ordinary purchase rejected/not confirmed for {}",
                kind.key()
            ));
        }
        return Ok(false);
    }
    let grid = world.resource::<PlanetGrid>();
    let home = world.resource::<HomeBase>();
    // Three separate flat areas of the preserved starter corridor.
    let axis = [home.forward, home.right(), -home.right()][setup.step];
    let dir = travel(home.anchor, axis, 27., grid.radius());
    teleport(world, dir)?;
    world.resource_mut::<Outbox>().push(ActionKind::Buy {
        item: ItemKey {
            category: Category::Fahrzeug,
            key: kind.key().into(),
        },
        at: dir,
    });
    setup.waiting = 1;
    Ok(false)
}
fn near_free_step(world: &mut World, setup: &mut Setup) -> Result<bool, String> {
    let grid = world.resource::<PlanetGrid>();
    if grid.radius() != f64::from(REVIEW_RADIUS)
        || grid.len() != 12
        || world.resource::<IceWorld>().volume().is_none()
    {
        return Err("Wrong compact test world".into());
    }
    let plan = near_free_plan(grid, world.resource::<HomeBase>().anchor);
    if setup.step == plan.len() {
        let progress = world.resource::<IceWorld>().total_progress();
        if !(0.8..1.).contains(&progress) {
            return Err(format!(
                "Measured real progress {:.2}% outside nearly-free target",
                progress * 100.
            ));
        }
        return Ok(true);
    }
    let (center, radius_m) = plan[setup.step];
    // One bounded developer environmental melt per actual fixed tick. All
    // gameplay machinery (heat application, paid receipts, dirty patches,
    // gas reveal, victory) remains on its ordinary path.
    world.resource_mut::<TickHits>().0.push(SurfaceHit {
        cause: Cause::Dev,
        shape: HitShape::Disc { center, radius_m },
        max_area_m2: None,
        thermal: Some(ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: REVIEW_HEAT,
        }),
    });
    setup.step += 1;
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn e115_whitelist_and_bounds() {
        assert_eq!(parse("seed 42").unwrap(), Command::New(Scenario::Start, 42));
        assert_eq!(
            parse("scenario fleet 18446744073709551615").unwrap(),
            Command::New(Scenario::Fleet, u64::MAX)
        );
        assert_eq!(
            parse("scenario near-free 77").unwrap(),
            Command::New(Scenario::NearFree, 77)
        );
        assert_eq!(parse("teleport 4").unwrap(), Command::Teleport(HexId(4)));
        assert_eq!(
            parse("save proof_42").unwrap(),
            Command::Save("proof_42".into())
        );
        for bad in [
            "save ../../official",
            "save C:\\official",
            "save CON.eis",
            "seed -1",
            "seed 18446744073709551616",
            "teleport 4294967296",
            "teleport nan",
            "scenario near-free 5 extra",
            "exec run",
            "weather storm",
            "seed 2;save x",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(parse(&"x".repeat(97)).is_err());
    }
    #[test]
    fn e115_gate_denies_all_nonlocal_normal_guest_host_and_pending_network_requests() {
        for mode in [Mode::Normal, Mode::Review, Mode::Demo, Mode::Sandbox] {
            for role in [Role::Solo, Role::Host, Role::Guest] {
                for (n, status) in [
                    NetStatus::Offline,
                    NetStatus::Waiting,
                    NetStatus::Connecting,
                    NetStatus::Connected,
                ]
                .into_iter()
                .enumerate()
                {
                    for explicit in [false, true] {
                        for empty in [false, true] {
                            assert_eq!(
                                permit(explicit, mode, role, PlayerId::HOST, &status, empty),
                                explicit
                                    && mode == Mode::Sandbox
                                    && role == Role::Solo
                                    && n == 0
                                    && empty
                            );
                            assert!(!permit(
                                explicit,
                                mode,
                                role,
                                PlayerId::GUEST,
                                &status,
                                empty
                            ));
                        }
                    }
                }
            }
        }
        assert!(!permitted(&World::new())); // even missing resource context fails closed
    }
    #[test]
    fn e115_compact_plan_is_bounded_and_real_volume_conservation() {
        let (mut b, s) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        b.welt.radius_m = REVIEW_RADIUS;
        b.welt.hex_ziel_m2 = 200.;
        let mut s = s.unwrap();
        s.relief.start_korridor_radius_m = 1.;
        s.relief.start_uebergang_m = 2.;
        b.validate().unwrap();
        let p = s.freeze(WorldSeed(77), &b.welt).unwrap();
        let grid = PlanetGrid::new(p.radius_m, p.hex_ziel_m2);
        let h = HomeBase::preview(&grid, &b.homebase);
        let plan = near_free_plan(&grid, h.anchor);
        assert_eq!(plan.len(), 11);
        assert_eq!(plan, near_free_plan(&grid, h.anchor));
        let mut v = crate::planet::volume_round::VolumeRound::new(p, &grid, &h).unwrap();
        let mut money = Ledger::default();
        money.money = (b.wirtschaft.startgeld - b.werkzeuge["atem"].preis).max(0.);
        for (center, radius_m) in plan {
            assert!(radius_m <= grid.radius());
            let thermal = ThermalHit {
                family: ToolFamily::Plasma,
                energy_uj: REVIEW_HEAT,
            };
            v.process(
                &grid,
                &b,
                &mut money,
                &[crate::planet::excavation::VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Dev,
                        shape: HitShape::Disc { center, radius_m },
                        max_area_m2: None,
                        thermal: Some(thermal),
                    },
                    thermal,
                }],
            )
            .unwrap();
        }
        let progress = v.field_progress_mean(grid.len());
        println!(
            "E115 compact near-free seed=77 fields={} complete={} progress={progress:.5} true_volume_m3={:.6} earned={:.6}",
            grid.len(),
            v.excavation.completed_count(),
            v.removed_m3(),
            money.earned
        );
        assert!((0.8..1.).contains(&progress));
        assert_eq!(money.completed as usize, v.excavation.completed_count());
        v.accounting.validate(&money, grid.len()).unwrap();
        v.accounting.validate_wallet(&money, &b).unwrap();
    }
}
