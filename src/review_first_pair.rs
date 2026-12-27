//! E105 ordinary two-player first purchase, same unmodified seed42 save as the
//! separate accelerated grove review. ONLY the real guest's existing native
//! key/mouse path earns and buys the Feuerstock; host observes actual network
//! input, ledger, receipt and inventory. No injected money/poses/thermal work.
use super::FirstMinuteReview;
use crate::{
    balancing::Balancing,
    economy::ledger::Ledger,
    net::sync::NetStatus,
    planet::ice::IceWorld,
    session::{GameState, Players, Role, types::*},
    shop::{Inventory, PurchaseFeedback, PurchaseKind},
};
use bevy::{
    prelude::*,
    render::view::screenshot::{Screenshot, save_to_disk},
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};

pub(super) fn matches(case: &str) -> bool {
    matches!(case, "first-minute-host" | "first-minute-guest")
}
#[derive(Resource)]
pub(super) struct NormalPair {
    root: PathBuf,
    png: PathBuf,
    role: Role,
    boot: Instant,
    started: Option<Instant>,
    guest_ready: bool,
    saw_guest_tool: bool,
    shot: bool,
    stable: Option<Instant>,
    fingerprint: Option<String>,
    marker: bool,
    failed: bool,
}
impl NormalPair {
    pub(super) fn guest_ready(&self) -> bool {
        self.guest_ready && self.role == Role::Guest && !self.failed
    }
    fn name(&self) -> &'static str {
        if self.role == Role::Host {
            "host"
        } else {
            "guest"
        }
    }
    fn path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }
}
fn fresh(path: &Path, text: &str) -> Result<(), String> {
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    f.write_all(text.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())
}
fn marker(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|s| s == "seed42-normal-pair")
}
fn same_file(a: &Path, b: &Path) -> bool {
    a.canonicalize()
        .ok()
        .zip(b.canonicalize().ok())
        .is_some_and(|(a, b)| a == b)
}
pub(super) fn install(app: &mut App, case: &str) {
    if !matches(case) {
        return;
    }
    let valid = (|| {
        let role = if case.ends_with("host") {
            Role::Host
        } else {
            Role::Guest
        };
        let root = PathBuf::from(std::env::var_os("EISPLANET_GROVE_PAIR_ROOT")?)
            .canonicalize()
            .ok()?;
        let png = PathBuf::from(std::env::var_os("EISPLANET_REVIEW_PNG")?);
        let parent = png.parent()?.canonicalize().ok()?;
        let args = std::env::args().skip(1).collect::<Vec<_>>();
        let empty = root.join("seed42-empty.eis");
        let cli = if role == Role::Host {
            args.len() == 4
                && args[0] == "--load-save"
                && same_file(Path::new(&args[1]), &empty)
                && args[2] == "--host"
                && args[3] == "0"
        } else {
            args.len() == 3
                && args[0] == "--join"
                && args[1]
                    .strip_prefix("127.0.0.1:")
                    .and_then(|p| p.parse::<u16>().ok())
                    .is_some_and(|p| p != 0)
        };
        (root.is_dir()
            && parent != root
            && parent.starts_with(&root)
            && !png.exists()
            && empty.is_file()
            && cli
            && !crate::session::volume_requested()
            && !root.join("normal-guest.done").exists()
            && !root.join("normal-host-shot.ready").exists()
            && (role == Role::Guest || !root.join("normal-host.ready").exists())
            && std::env::var("EISPLANET_REVIEW_FRAMES").as_deref() == Ok("6000"))
        .then_some((root, png, role))
    })();
    let Some((root, png, role)) = valid else {
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            error!("NORMAL_PAIR_FAILED unsafe/nonfresh paths or non-loopback args");
            exit.write(AppExit::error());
        });
        return;
    };
    app.insert_resource(NormalPair {
        root,
        png,
        role,
        boot: Instant::now(),
        started: None,
        guest_ready: false,
        saw_guest_tool: false,
        shot: false,
        stable: None,
        fingerprint: None,
        marker: false,
        failed: false,
    });
}
fn connected(world: &World) -> bool {
    *world.resource::<NetStatus>() == NetStatus::Connected
        && [PlayerId::HOST, PlayerId::GUEST].into_iter().all(|id| {
            world
                .resource::<Players>()
                .get(id)
                .is_some_and(|a| a.connected)
        })
}
fn initial(world: &World) -> Result<(), String> {
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("actual volume world missing")?;
    let ledger = world.resource::<Ledger>();
    let cfg = world.resource::<Balancing>();
    let stock = world.resource::<Inventory>();
    if v.profile.seed.0 != 42
        || v.profile.radius_m != 2000.0
        || v.removed_m3() != 0.0
        || v.accounting.last_seq().is_some()
        || ledger.earned != 0.0
        || ledger.completed != 0
        || ledger.money != cfg.wirtschaft.startgeld
        || stock.tools.len() != 1
        || !stock.tools.contains("atem")
    {
        return Err("initial actual seed42 round was not ordinary unmodified starter state".into());
    }
    Ok(())
}
fn confirmed(world: &World) -> Result<Option<String>, String> {
    let stock = world.resource::<Inventory>();
    if !stock.tools.contains("feuerstock") {
        return Ok(None);
    }
    let Some(order) = world.resource::<PurchaseFeedback>().0.get(&PlayerId::GUEST) else {
        return Ok(None);
    };
    if !matches!(&order.kind,PurchaseKind::Buy(item) if item.category==Category::Werkzeug && item.key=="feuerstock")
        || order.reason.is_some()
        || order.seq == 0
    {
        return Err("first stock change lacked real accepted guest purchase receipt".into());
    }
    let ledger = world.resource::<Ledger>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("missing actual volume")?;
    let cfg = world.resource::<Balancing>();
    let price = cfg.werkzeuge["feuerstock"].preis;
    let Some(seq) = v.accounting.last_seq() else {
        return Ok(None);
    };
    let removed = v.removed_m3();
    if stock.tools.len() != 2
        || ledger.earned <= 0.0
        || removed <= 0.0
        || ledger.completed != 0
        || (ledger.money - (cfg.wirtschaft.startgeld + ledger.earned - price)).abs() > 1e-8
    {
        return Err("actual earned-minus-first-purchase accounting mismatch".into());
    }
    if world
        .resource::<Players>()
        .get(PlayerId::GUEST)
        .is_some_and(|a| a.using_tool || a.motion.velocity.length() > 0.05)
    {
        return Ok(None);
    }
    Ok(Some(format!(
        "42|{}|{}|{:016x}|{:016x}|{:016x}|{:016x}",
        seq,
        order.seq,
        ledger.money.to_bits(),
        ledger.earned.to_bits(),
        removed.to_bits(),
        price.to_bits()
    )))
}
fn picture(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| m.len() > 1024)
}
fn step(world: &mut World, p: &mut NormalPair) -> Result<(), String> {
    if p.started.is_none() {
        if !connected(world) {
            return Ok(());
        }
        if std::env::var_os("EISPLANET_REVIEW_AUDIO_READY")
            .is_some_and(|path| !PathBuf::from(path).is_file())
        {
            return Ok(());
        }
        if p.role == Role::Guest && !marker(&p.path("normal-host.ready")) {
            return Ok(());
        }
        initial(world)?;
        if p.role == Role::Host {
            fresh(&p.path("normal-host.ready"), "seed42-normal-pair")?;
        }
        p.started = Some(Instant::now());
        p.guest_ready = p.role == Role::Guest;
        info!(
            "NORMAL_PAIR_BEGIN role={} seed=42 real_initial_ledger=true no_test_money=true guest_native_input_only=true",
            p.name()
        );
    }
    // Disconnect intentionally clears ephemeral guest purchase feedback. The
    // host must use its already verified capture/fingerprint, not require a
    // transient receipt that production correctly removed on guest departure.
    if p.role == Role::Host && p.marker && !connected(world) && marker(&p.path("normal-guest.done"))
    {
        info!("NORMAL_PAIR_COMPLETE role=host actual_guest_disconnect=true");
        world.write_message(AppExit::Success);
        return Ok(());
    }
    if let Some(guest) = world.resource::<Players>().get(PlayerId::GUEST) {
        p.saw_guest_tool |= guest.using_tool;
    }
    if world
        .resource::<Players>()
        .get(PlayerId::HOST)
        .is_some_and(|a| a.using_tool)
    {
        return Err("passive host unexpectedly used a tool".into());
    }
    if p.role == Role::Guest && world.resource::<FirstMinuteReview>().bought.is_none() {
        return Ok(());
    }
    let Some(fingerprint) = confirmed(world)? else {
        return Ok(());
    };
    if !p.saw_guest_tool {
        return Err("peer never saw ordinary guest tool activity".into());
    }
    if !p.shot {
        if !connected(world) {
            return Err("peer disconnected before actual first-purchase capture".into());
        }
        if p.fingerprint.as_ref() != Some(&fingerprint) {
            p.fingerprint = Some(fingerprint.clone());
            p.stable = Some(Instant::now());
            return Ok(());
        }
        if p.stable.is_none_or(|t| t.elapsed().as_secs_f64() < 0.8) {
            return Ok(());
        }
        if p.png.exists() {
            return Err("first purchase screenshot already present".into());
        }
        let ledger = world.resource::<Ledger>();
        let removed = world.resource::<IceWorld>().volume().unwrap().removed_m3();
        info!(
            "NORMAL_PAIR_PURCHASE role={} fingerprint={} earned={:.9} money={:.9} removed_m3={removed:.9} actual_guest_receipt=true elapsed_s={:.3}",
            p.name(),
            fingerprint,
            ledger.earned,
            ledger.money,
            p.started.unwrap().elapsed().as_secs_f64()
        );
        world
            .spawn(Screenshot::primary_window())
            .observe(save_to_disk(p.png.clone()));
        p.shot = true;
    }
    if p.fingerprint.as_ref() != Some(&fingerprint) {
        return Err("first purchase fingerprint changed after capture".into());
    }
    if p.shot && picture(&p.png) {
        if p.role == Role::Host {
            if !p.marker {
                fresh(&p.path("normal-host-shot.ready"), "seed42-normal-pair")?;
                p.marker = true;
            }
            if !connected(world) && marker(&p.path("normal-guest.done")) {
                info!("NORMAL_PAIR_COMPLETE role=host actual_guest_disconnect=true");
                world.write_message(AppExit::Success);
            }
        } else if marker(&p.path("normal-host-shot.ready")) && !p.marker {
            fresh(&p.path("normal-guest.done"), "seed42-normal-pair")?;
            p.marker = true;
            info!("NORMAL_PAIR_COMPLETE role=guest native_first_purchase=true");
            world.write_message(AppExit::Success);
        }
    }
    Ok(())
}
pub(super) fn frame(world: &mut World, frame: u32, case: &str) -> bool {
    if !matches(case) {
        return false;
    }
    if !world.contains_resource::<NormalPair>() {
        return true;
    }
    world.resource_scope(|world, mut p: Mut<NormalPair>| {
        if p.failed {
            return;
        }
        if p.boot.elapsed().as_secs_f64() > 110.0 || frame > 18000 {
            p.failed = true;
            error!("NORMAL_PAIR_FAILED bounded timeout role={}", p.name());
            world.write_message(AppExit::error());
            return;
        }
        if frame < 20
            || *world.resource::<State<GameState>>().get() != GameState::Playing
            || *world.resource::<Role>() != p.role
        {
            return;
        }
        if let Err(e) = step(world, &mut p) {
            p.failed = true;
            error!("NORMAL_PAIR_FAILED role={}: {e}", p.name());
            world.write_message(AppExit::error());
        }
    });
    true
}
