//! E195 intentionally recorded diagnostic runs, not E125 visual timelapse.
//! Replay is a detached CPU-only projection: actual E97/E101 volume and
//! actual ShopPlugin hand/scanner purchases plus observed guest presence.
//! It never replays input into the live app, calls sockets, saves, or records.
use crate::{
    balancing::{Balancing, strata::WorldProfile},
    economy::{
        ledger::{Ledger, LedgerPlugin},
        volume::VolumeReceipt,
    },
    game::home_base::HomeBase,
    net::sync::{NetRequests, NetStatus},
    planet::{
        excavation::VolumeHit,
        grid::PlanetGrid,
        ice::{IcePlugin, IceWorld},
    },
    session::{
        self, GameState, Inbox, LocalPlayer, Players, Role, SimSet, SnapshotEpoch, TickActions,
        TickHits, TickVolume, types::*,
    },
    shop::{Inventory, PurchaseFeedback, PurchaseKind, ShopPlugin},
    test_world::{self, Mode},
};
use bevy::{math::DVec3, prelude::*, state::app::StatesPlugin};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
};

const MAGIC: &[u8; 8] = b"EISRPLY1";
const FORMAT: u32 = 1;
// Bump on replay-relevant simulation, registry, quantization or
// purchase-receipt interpretation changes, independently of E125.
const RULE_VERSION: u32 = 1;
const ENABLE: &str = "EISPLANET_DEV_REPLAY";
const CAPTURE_TICKS: &str = "EISPLANET_DEV_REPLAY_TICKS";
const REPLAY: &str = "EISPLANET_DEV_REPLAY_READ";
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_TICKS: usize = 1200;
const MAX_HITS: usize = 16;
const MAX_COMMANDS: usize = 8;
const MAX_PATCHES: usize = 2048;
const MAX_PATCH_BYTES: usize = 4 * 1024 * 1024;
const MAX_FOOTPRINT_M2: f64 = 128.;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
enum Guest {
    Absent,
    Offline,
    Connected,
}
fn presence(world: &World) -> Result<Guest, String> {
    let players = world.get_resource::<Players>().ok_or("Missing Players")?;
    if players.0.len() > 2
        || players
            .0
            .iter()
            .any(|p| !matches!(p.id, PlayerId::HOST | PlayerId::GUEST))
        || !players.get(PlayerId::HOST).is_some_and(|p| p.connected)
    {
        return Err("Invalid diagnostic roster".into());
    }
    Ok(match players.get(PlayerId::GUEST) {
        None => Guest::Absent,
        Some(p) if p.connected => Guest::Connected,
        Some(_) => Guest::Offline,
    })
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Sum {
    ice: u64,
    wallet: u64,
    inventory: u64,
    roster: Guest,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct ConfirmedPurchase {
    player: PlayerId,
    seq: u32,
    kind: PurchaseKind,
    accepted: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
struct Frame {
    tick: u64,
    roster: Guest,
    // These are actual accepted host queue actions, not new guest messages.
    commands: Vec<Action>,
    // SurfaceHit's old serde intentionally skips thermal. VolumeHit's
    // separate thermal member is the authoritative captured offer.
    hits: Vec<VolumeHit>,
    volume_receipt: Option<VolumeReceipt>,
    purchases: Vec<ConfirmedPurchase>,
    expected: Sum,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Recording {
    format: u32,
    rules: u32,
    protocol: u32,
    source: String,
    profile: WorldProfile,
    values: Balancing,
    initial: Sum,
    frames: Vec<Frame>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Divergence {
    pub tick: u64,
    pub component: &'static str,
    pub expected: String,
    pub actual: String,
}
fn mismatch<T: std::fmt::Debug>(
    tick: u64,
    component: &'static str,
    expected: &T,
    actual: &T,
) -> Divergence {
    Divergence {
        tick,
        component,
        expected: format!("{expected:?}"),
        actual: format!("{actual:?}"),
    }
}
fn compare(tick: u64, a: Sum, b: Sum) -> Option<Divergence> {
    if a.ice != b.ice {
        Some(mismatch(tick, "depth/material/accounting", &a.ice, &b.ice))
    } else if a.wallet != b.wallet {
        Some(mismatch(tick, "wallet", &a.wallet, &b.wallet))
    } else if a.inventory != b.inventory {
        Some(mismatch(tick, "inventory", &a.inventory, &b.inventory))
    } else if a.roster != b.roster {
        Some(mismatch(tick, "guest_presence", &a.roster, &b.roster))
    } else {
        None
    }
}
struct Digest(u64);
impl Digest {
    fn new() -> Self {
        Self(0xcbf29ce484222325)
    }
    fn bytes(&mut self, data: &[u8]) {
        for b in (data.len() as u64).to_le_bytes().iter().chain(data) {
            self.0 = (self.0 ^ u64::from(*b)).wrapping_mul(0x100000001b3);
        }
    }
    fn value(&mut self, v: &impl Serialize) -> Result<(), String> {
        let bytes = postcard::to_stdvec(v).map_err(|e| e.to_string())?;
        if bytes.len() > MAX_BYTES {
            return Err("Diagnostic state exceeds budget".into());
        }
        self.bytes(&bytes);
        Ok(())
    }
}
fn digest(world: &World) -> Result<Sum, String> {
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("Volume-only diagnosis")?;
    let mut ice = Digest::new();
    ice.value(&v.simulation_tick)?;
    // Exact material ledgers and exact encoded changed tiles (including
    // sub-mm residual heat), not progress/FPS approximations or screen LOD.
    let mut fields = 0;
    for (hex, f) in v.excavation.field_ledgers() {
        fields += 1;
        if fields > MAX_PATCHES {
            return Err("Field budget exceeded".into());
        }
        ice.value(&(hex, f))?;
    }
    let mut count = 0;
    let mut bytes = 0;
    for key in v.excavation.depth().changed_keys() {
        count += 1;
        if count > MAX_PATCHES {
            return Err("Patch budget exceeded".into());
        }
        let tile = v.excavation.depth().snapshot_patch(key);
        bytes += tile.len();
        if bytes > MAX_PATCH_BYTES {
            return Err("Patch byte budget exceeded".into());
        }
        ice.value(&(key.hex, key.x, key.y))?;
        ice.bytes(&tile);
    }
    ice.value(&v.accounting)?;
    let mut wallet = Digest::new();
    wallet.value(world.resource::<Ledger>())?;
    let mut inventory = Digest::new();
    inventory.value(&world.resource::<Inventory>().tools)?;
    Ok(Sum {
        ice: ice.0,
        wallet: wallet.0,
        inventory: inventory.0,
        roster: presence(world)?,
    })
}
fn ascii_key(key: &str) -> bool {
    !key.is_empty()
        && key.len() <= 64
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}
fn accepted_command(action: &Action) -> bool {
    matches!(action.player, PlayerId::HOST | PlayerId::GUEST)
        && action.seq > 0
        && match &action.kind {
            ActionKind::Buy { item, at } => {
                ascii_key(&item.key)
                    && at.is_finite()
                    && (item.category == Category::Werkzeug
                        || (item.category == Category::Ausruestung
                            && crate::ui::ice_scanner::key_level(&item.key).is_some()))
            }
            ActionKind::SelectTool(k) => ascii_key(k),
            _ => false,
        }
}
fn bounded_offer(hit: &VolumeHit, radius: f64) -> Option<f64> {
    let unit = |d: DVec3| d.is_finite() && (d.length_squared() - 1.).abs() < 1e-5;
    let length = |x: f64| x.is_finite() && x > 0. && x <= 8. && x <= radius;
    if !matches!(
        hit.surface.cause,
        Cause::Dev | Cause::Player(PlayerId::HOST) | Cause::Player(PlayerId::GUEST)
    ) || hit.thermal.energy_uj == 0
        || hit
            .surface
            .max_area_m2
            .is_some_and(|a| !a.is_finite() || a <= 0. || a > MAX_FOOTPRINT_M2)
    {
        return None;
    }
    match hit.surface.shape {
        HitShape::Disc { center, radius_m } if unit(center) && length(radius_m) => {
            Some(std::f64::consts::PI * radius_m.powi(2))
        }
        HitShape::Lane { from, to, width_m } if unit(from) && unit(to) && length(width_m) => {
            Some(width_m * (from.angle_between(to) * radius + width_m))
        }
        HitShape::Cone {
            apex,
            to,
            end_width_m,
        } if unit(apex) && unit(to) && length(end_width_m) => {
            Some(end_width_m * (apex.angle_between(to) * radius + end_width_m))
        }
        _ => None,
    }
}
fn validate_frame(f: &Frame, radius: f64) -> Result<(), String> {
    if f.commands.len() > MAX_COMMANDS || f.hits.len() > MAX_HITS || f.purchases.len() > 2 {
        return Err("Tick record limit".into());
    }
    let mut buyers = [false; 2];
    let mut sequence = [0; 2];
    for a in &f.commands {
        if !accepted_command(a) || (a.player == PlayerId::GUEST && f.roster != Guest::Connected) {
            return Err("Unsupported/nonlocal command".into());
        }
        let slot = usize::from(a.player.0);
        if a.seq <= sequence[slot] {
            return Err("Command sequence is not increasing".into());
        }
        sequence[slot] = a.seq;
        if matches!(&a.kind, ActionKind::Buy { .. }) {
            if buyers[slot] {
                return Err(
                    "At most one purchase per player/tick for unambiguous confirmations".into(),
                );
            }
            buyers[slot] = true;
        }
    }
    let mut area = 0.;
    for hit in &f.hits {
        area += bounded_offer(hit, radius).ok_or("Invalid or unsupported confirmed melt offer")?;
    }
    if area > MAX_FOOTPRINT_M2 {
        return Err("Diagnostic footprint budget exceeded".into());
    }
    for p in &f.purchases {
        if !f.commands.iter().any(|a|a.player==p.player&&a.seq==p.seq&&
            matches!((&a.kind,&p.kind),(ActionKind::Buy{item,..},PurchaseKind::Buy(k)) if item==k)){
            return Err("Purchase not tied to captured order".into());
        }
    }
    if f.purchases.len() != buyers.iter().filter(|&&b| b).count() {
        return Err("Missing purchase confirmation".into());
    }
    if f.volume_receipt.as_ref().is_some_and(|r| {
        !r.total_money().is_finite() || r.total_money() < 0. || r.completed.len() > MAX_PATCHES
    }) {
        return Err("Malformed volume receipt".into());
    }
    Ok(())
}
impl Recording {
    fn validate(&self) -> Result<(), String> {
        if self.format != FORMAT || self.rules != RULE_VERSION || self.protocol != session::PROTOCOL
        {
            return Err("Incompatible diagnostic format/rules/protocol".into());
        }
        if !(self.source == "unknown"
            || (matches!(self.source.len(), 40 | 64)
                && self.source.bytes().all(|b| b.is_ascii_hexdigit())))
        {
            return Err("Invalid source revision".into());
        }
        self.values.validate()?;
        self.profile.validate()?;
        self.profile.strata.validate_catalog(&self.values)?;
        if self.profile.radius_m != f64::from(self.values.welt.radius_m)
            || self.profile.hex_ziel_m2 != self.values.welt.hex_ziel_m2
            || self.profile.abschluss_prozent != self.values.welt.abschluss_prozent
            || self.profile.gasfeld_chance_pro_hex != self.values.welt.gasfeld_chance_pro_hex
            || self.profile.radius_m > 2000.
            || self.profile.strata.verteilung.max_saeule_m > 24.
            || PlanetGrid::checked_field_count(self.profile.radius_m, self.profile.hex_ziel_m2)?
                > 5000
            || self.frames.len() > MAX_TICKS
            || self.frames.is_empty()
        {
            return Err("Incompatible geometry/diagnostic budget".into());
        }
        let mut last = [0u32; 2];
        let mut roster = self.initial.roster;
        let mut total_area = 0.;
        let mut last_receipt = 0u64;
        for (i, f) in self.frames.iter().enumerate() {
            if f.tick != i as u64 + 1 {
                return Err("Missing/reordered diagnostic tick".into());
            }
            validate_frame(f, self.profile.radius_m)?;
            if roster != Guest::Connected && f.roster == Guest::Connected {
                last[1] = 0;
            }
            roster = f.roster;
            for a in &f.commands {
                let s = &mut last[usize::from(a.player.0)];
                if a.seq <= *s {
                    return Err("Repeated captured host order".into());
                }
                *s = a.seq;
            }
            if let Some(r) = &f.volume_receipt {
                if r.seq <= last_receipt {
                    return Err("Repeated confirmed volume receipt".into());
                }
                last_receipt = r.seq;
            }
            for h in &f.hits {
                total_area += bounded_offer(h, self.profile.radius_m).unwrap();
            }
            if total_area > 12000. {
                return Err("Diagnostic total work budget exceeded".into());
            }
        }
        Ok(())
    }
    pub(crate) fn encode(&self) -> Result<Vec<u8>, String> {
        self.validate()?;
        let p = postcard::to_stdvec(self).map_err(|e| e.to_string())?;
        if p.len() > MAX_BYTES - 8 {
            return Err("Diagnostic file too large".into());
        }
        let mut data = MAGIC.to_vec();
        data.extend(p);
        Ok(data)
    }
    pub(crate) fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_BYTES || !bytes.starts_with(MAGIC) {
            return Err("Invalid diagnostic envelope".into());
        }
        let (r, tail): (Self, &[u8]) =
            postcard::take_from_bytes(&bytes[8..]).map_err(|e| e.to_string())?;
        if !tail.is_empty() {
            return Err("Trailing diagnostic bytes".into());
        }
        r.validate()?;
        Ok(r)
    }
}
fn purchases(world: &World, commands: &[Action]) -> Result<Vec<ConfirmedPurchase>, String> {
    let mut out = Vec::new();
    for a in commands {
        if !matches!(&a.kind, ActionKind::Buy { .. }) {
            continue;
        }
        let receipt = world
            .resource::<PurchaseFeedback>()
            .0
            .get(&a.player)
            .filter(|r| r.seq == a.seq)
            .ok_or("Actual purchase feedback missing")?;
        out.push(ConfirmedPurchase {
            player: a.player,
            seq: a.seq,
            kind: receipt.kind.clone(),
            accepted: receipt.reason.is_none(),
        });
    }
    Ok(out)
}

#[derive(Resource, Default)]
struct Offers(Vec<VolumeHit>);
fn apply_offers(mut src: ResMut<Offers>, mut target: ResMut<TickHits>) {
    for mut h in std::mem::take(&mut src.0) {
        h.surface.thermal = Some(h.thermal);
        target.0.push(h.surface);
    }
}
fn apply_roster(world: &mut World, target: Guest) -> Result<(), String> {
    let prior = presence(world)?;
    if prior == target {
        return Ok(());
    }
    if target == Guest::Absent {
        return Err("Guest disappearance unsupported; expect disconnect".into());
    }
    if prior == Guest::Absent {
        let spawn = crate::game::home_base::spawn_for(world, PlayerId::GUEST);
        world.resource_mut::<Players>().join(PlayerId::GUEST, spawn);
    }
    {
        let mut players = world.resource_mut::<Players>();
        let p = players
            .get_mut(PlayerId::GUEST)
            .ok_or("Missing simulated guest")?;
        p.connected = target == Guest::Connected;
        p.using_tool = false;
    }
    world
        .resource_mut::<PurchaseFeedback>()
        .0
        .remove(&PlayerId::GUEST);
    world
        .resource_mut::<crate::player::locomotion::WalkInputs>()
        .remove(PlayerId::GUEST);
    world
        .resource_mut::<crate::player::jetpack::Jetpacks>()
        .stop_player(PlayerId::GUEST);
    if target == Guest::Connected {
        world
            .resource_mut::<Ledger>()
            .forget_orders(PlayerId::GUEST);
    }
    Ok(())
}
fn fresh(values: Balancing, profile: WorldProfile, roster: Guest) -> Result<App, String> {
    // Detached World: no renderer/game audio, network, file-save, Victory,
    // Achievement or preferences plugins. Never update live World.
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        StatesPlugin,
        session::SessionPlugin,
        IcePlugin,
        LedgerPlugin,
        ShopPlugin,
    ))
    .init_resource::<Offers>()
    .add_systems(FixedUpdate, apply_offers.in_set(SimSet::Tools));
    let w = app.world_mut();
    session::begin_volume_session(w, Role::Solo, PlayerId::HOST, values, profile)?;
    let spawn = crate::game::home_base::spawn_for(w, PlayerId::HOST);
    w.resource_mut::<Players>().join(PlayerId::HOST, spawn);
    apply_roster(w, roster)?;
    w.run_schedule(StateTransition);
    Ok(app)
}
fn run_detached(record: &Recording) -> Result<Option<Divergence>, String> {
    record.validate()?;
    let mut app = fresh(
        record.values.clone(),
        record.profile.clone(),
        record.initial.roster,
    )?;
    let w = app.world_mut();
    if let Some(d) = compare(0, record.initial, digest(w)?) {
        return Ok(Some(d));
    }
    for f in &record.frames {
        apply_roster(w, f.roster)?;
        w.resource_mut::<Inbox>().0 = f.commands.clone();
        w.resource_mut::<Offers>().0 = f.hits.clone();
        w.run_schedule(FixedUpdate);
        let got = &w.resource::<TickVolume>().receipt;
        if got != &f.volume_receipt {
            return Ok(Some(mismatch(
                f.tick,
                "confirmed_volume_receipt",
                &f.volume_receipt,
                got,
            )));
        }
        let got = purchases(w, &f.commands)?;
        if got != f.purchases {
            return Ok(Some(mismatch(
                f.tick,
                "confirmed_purchase",
                &f.purchases,
                &got,
            )));
        }
        if let Some(d) = compare(f.tick, f.expected, digest(w)?) {
            return Ok(Some(d));
        }
    }
    Ok(None)
}
fn isolated(world: &World) -> bool {
    let ctx = test_world::for_world(world);
    cfg!(all(debug_assertions, feature = "dev-tools"))
        && std::env::var(ENABLE).is_ok_and(|s| s == "1")
        && matches!(ctx.mode(), Mode::Sandbox | Mode::Review)
        && ctx.data_root().is_some()
        && ctx.data_root() == test_world::active().data_root()
        && !test_world::official_progress_allowed(world)
        && world
            .get_resource::<LocalPlayer>()
            .is_some_and(|p| p.0 == PlayerId::HOST)
}
/// Read/validate supplied bounded bytes and run only on a fresh detached CPU
/// app. The calling live test app is never mutated. Normal worlds, hosts
/// listening for guests, and guests themselves cannot invoke playback.
pub(crate) fn replay_local(world: &World, bytes: &[u8]) -> Result<Option<Divergence>, String> {
    if !isolated(world)
        || world.get_resource::<Role>() != Some(&Role::Solo)
        || world.get_resource::<NetStatus>() != Some(&NetStatus::Offline)
        || !world
            .get_resource::<NetRequests>()
            .is_some_and(|r| r.0.is_empty())
    {
        return Err("Replay needs explicit isolated offline Solo developer context".into());
    }
    run_detached(&Recording::decode(bytes)?)
}

#[derive(Resource)]
struct Capture {
    record: Option<Recording>,
    pending: Option<Frame>,
    epoch: Option<u64>,
    goal: usize,
    root: PathBuf,
    finished: bool,
    bytes: usize,
    area: f64,
}
impl Capture {
    fn fail(&mut self, why: impl std::fmt::Display) {
        warn!("E195_CAPTURE_ABORTED {why}");
        self.record = None;
        self.pending = None;
        self.finished = true;
    }
}
pub(crate) fn install(app: &mut App) {
    if !isolated(app.world()) {
        return;
    }
    if std::env::var(REPLAY).is_ok_and(|s| s == "1") {
        if std::env::var_os(CAPTURE_TICKS).is_some() {
            warn!("E195 choose capture OR playback");
        } else {
            app.add_systems(Startup, read_diagnosis);
        }
        return;
    }
    let Some(goal) = std::env::var(CAPTURE_TICKS)
        .ok()
        .and_then(|n| n.parse::<usize>().ok())
        .filter(|n| (1..=MAX_TICKS).contains(n))
    else {
        return;
    };
    let Some(root) = test_world::active()
        .root()
        .and_then(|r| fs::canonicalize(r).ok())
    else {
        return;
    };
    app.insert_resource(Capture {
        record: None,
        pending: None,
        epoch: None,
        goal,
        root,
        finished: false,
        bytes: 0,
        area: 0.,
    })
    .add_systems(
        FixedUpdate,
        capture_input
            .after(SimSet::Input)
            .before(SimSet::Movement)
            .run_if(in_state(GameState::Playing)),
    )
    .add_systems(
        FixedUpdate,
        capture_hits
            .after(SimSet::Tools)
            .after(super::console::fixture_step)
            .before(SimSet::Thaw)
            .run_if(in_state(GameState::Playing)),
    )
    .add_systems(
        FixedUpdate,
        capture_result
            .after(SimSet::AfterThaw)
            .before(SimSet::Output)
            .run_if(in_state(GameState::Playing)),
    );
}
fn read_diagnosis(world: &mut World) {
    let result = (|| -> Result<Option<Divergence>, String> {
        if !isolated(world) {
            return Err("Not isolated".into());
        }
        let root = fs::canonicalize(test_world::active().root().ok_or("Missing marked root")?)
            .map_err(|e| e.to_string())?;
        let path = root.join("e195-diagnosis.replay");
        let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if !meta.is_file()
            || meta.file_type().is_symlink()
            || meta.len() > MAX_BYTES as u64
            || fs::canonicalize(&path).map_err(|e| e.to_string())?.parent() != Some(root.as_path())
        {
            return Err("Not a bounded local replay file".into());
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .map_err(|e| e.to_string())?
            .take((MAX_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|e| e.to_string())?;
        replay_local(world, &bytes)
    })();
    match result {
        Ok(None) => info!("E195_REPLAY_MATCH all captured receipt/checkpoint ticks agree"),
        Ok(Some(div)) => error!(
            "E195_REPLAY_DIVERGENCE tick={} component={} expected={} actual={}",
            div.tick, div.component, div.expected, div.actual
        ),
        Err(e) => warn!("E195_REPLAY_REJECTED {e}"),
    }
}
fn can_capture(world: &World) -> bool {
    isolated(world)
        && world
            .get_resource::<Role>()
            .is_some_and(|r| matches!(r, Role::Solo | Role::Host))
        && world.get_resource::<crate::input::InputMode>() != Some(&crate::input::InputMode::Menu)
}
fn capture_input(world: &mut World) {
    world.resource_scope(|w,c:Mut<Capture>|{
        let mut c=c;
        if c.finished{return;}
        if !can_capture(w){c.fail("Authority/pause changed");return;}
        let result=(||->Result<(),String>{
            let v=w.resource::<IceWorld>().volume().ok_or("Volume world required")?;
            let epoch=w.resource::<SnapshotEpoch>().0;
            if c.record.is_none(){
                if v.simulation_tick!=0||v.excavation.field_ledgers().next().is_some(){return Err("Capture starts only with fresh generated round".into());}
                c.epoch=Some(epoch);
                c.record=Some(Recording{
                    format:FORMAT,rules:RULE_VERSION,protocol:session::PROTOCOL,
                    source:option_env!("EISPLANET_SOURCE_COMMIT").unwrap_or("unknown").into(),
                    profile:v.profile.clone(),values:w.resource::<Balancing>().clone(),
                    initial:digest(w)?,frames:Vec::new()
                });
            }
            if c.epoch!=Some(epoch)||c.pending.is_some(){return Err("Round changed/missing prior fixed tick".into());}
            let mut commands=Vec::new();
            for a in &w.resource::<TickActions>().0{
                if accepted_command(a){commands.push(a.clone());}
                else if matches!(&a.kind,ActionKind::Buy{..}|ActionKind::Place{..}|ActionKind::Upgrade{..}|ActionKind::EnterVehicle(_)|ActionKind::AssignDriver{..}|ActionKind::AssignRobot{..}){
                    return Err("Unsupported machinery/equipment transaction; stop instead of incomplete replay".into());
                }
            }
            // Only captured volume offers, hand/scanner purchases and observed
            // roster are deterministic in this projection. Movement and tool
            // aim are already resolved into the physical offers; never re-emit.
            c.pending=Some(Frame{tick:v.simulation_tick+1,roster:presence(w)?,commands,hits:Vec::new(),
                volume_receipt:None,purchases:Vec::new(),expected:digest(w)?});
            Ok(())
        })();
        if let Err(e)=result{c.fail(e);}
    });
}
fn capture_hits(world: &mut World) {
    world.resource_scope(|w, c: Mut<Capture>| {
        let mut c = c;
        let Some(f) = &mut c.pending else {
            return;
        };
        let hits = &w.resource::<TickHits>().0;
        if hits.len() > MAX_HITS {
            c.fail("Too many offers");
            return;
        }
        let mut out = Vec::new();
        for h in hits {
            let Some(thermal) = h.thermal else {
                c.fail("Offer lacks authoritative heat");
                return;
            };
            out.push(VolumeHit {
                surface: *h,
                thermal,
            });
        }
        f.hits = out;
    });
}
fn capture_result(world: &mut World) {
    world.resource_scope(|w, c: Mut<Capture>| {
        let mut c = c;
        let Some(mut f) = c.pending.take() else {
            return;
        };
        let result = (|| -> Result<(), String> {
            if !can_capture(w) {
                return Err("Capture context lost".into());
            }
            let v = w
                .resource::<IceWorld>()
                .volume()
                .ok_or("Volume world lost")?;
            if f.tick != v.simulation_tick {
                return Err("Fixed volume tick not processed".into());
            }
            f.volume_receipt = w.resource::<TickVolume>().receipt.clone();
            f.purchases = purchases(w, &f.commands)?;
            f.expected = digest(w)?;
            validate_frame(&f, v.profile.radius_m)?;
            c.bytes = c
                .bytes
                .checked_add(postcard::to_stdvec(&f).map_err(|e| e.to_string())?.len())
                .ok_or("Capture size overflow")?;
            c.area += f
                .hits
                .iter()
                .map(|h| bounded_offer(h, v.profile.radius_m).unwrap())
                .sum::<f64>();
            if c.bytes > MAX_BYTES / 2 || c.area > 12000. {
                return Err("Capture exceeded bounded work/bytes".into());
            }
            let goal = c.goal;
            let rec = c.record.as_mut().ok_or("Missing recording")?;
            rec.frames.push(f);
            if rec.frames.len() == goal {
                let bytes = rec.encode()?;
                let root = test_world::active().root().ok_or("Test root missing")?;
                if !isolated(w) || fs::canonicalize(root).map_err(|e| e.to_string())? != c.root {
                    return Err("Isolated marker root changed".into());
                }
                let path = c.root.join("e195-diagnosis.replay");
                let mut file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(path)
                    .map_err(|e| e.to_string())?;
                file.write_all(&bytes)
                    .and_then(|_| file.sync_all())
                    .map_err(|e| e.to_string())?;
                info!(
                    "E195_CAPTURE_READY {} ticks, {} bytes, local isolated e195-diagnosis.replay",
                    c.goal,
                    bytes.len()
                );
                c.finished = true;
            }
            Ok(())
        })();
        if let Err(e) = result {
            c.fail(e);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::{ToolFamily, WorldSeed},
        tools::thermal::ThermalHit,
    };
    fn fixture() -> Recording {
        let (mut b, s) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        b.wirtschaft.startgeld = b.werkzeuge["feuerstock"].preis + b.werkzeuge["atem"].preis + 1.;
        let profile = s.unwrap().freeze(WorldSeed(77), &b.welt).unwrap();
        let mut app = fresh(b.clone(), profile.clone(), Guest::Absent).unwrap();
        let w = app.world_mut();
        let initial = digest(w).unwrap();
        let dir = w.resource::<HomeBase>().anchor;
        let mut frames = Vec::new();
        for (i, roster) in [
            Guest::Absent,
            Guest::Connected,
            Guest::Offline,
            Guest::Connected,
        ]
        .into_iter()
        .enumerate()
        {
            apply_roster(w, roster).unwrap();
            let commands = if i == 1 || i == 3 {
                vec![Action {
                    player: PlayerId::GUEST,
                    seq: 1,
                    kind: ActionKind::Buy {
                        item: ItemKey {
                            category: Category::Werkzeug,
                            key: "feuerstock".into(),
                        },
                        at: dir,
                    },
                }]
            } else {
                Vec::new()
            };
            // Bounded synthetic test setup through the true E97/E101+Shop
            // path; not a native input-aiming/network test.
            let hits = if i == 0 {
                vec![VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Dev,
                        shape: HitShape::Disc {
                            center: dir,
                            radius_m: 1.,
                        },
                        max_area_m2: None,
                        thermal: None,
                    },
                    thermal: ThermalHit {
                        family: ToolFamily::Breath,
                        energy_uj: 10_000_000,
                    },
                }]
            } else {
                vec![]
            };
            w.resource_mut::<Inbox>().0 = commands.clone();
            w.resource_mut::<Offers>().0 = hits.clone();
            w.run_schedule(FixedUpdate);
            frames.push(Frame {
                tick: i as u64 + 1,
                roster,
                commands: commands.clone(),
                hits,
                volume_receipt: w.resource::<TickVolume>().receipt.clone(),
                purchases: purchases(w, &commands).unwrap(),
                expected: digest(w).unwrap(),
            });
        }
        assert!(
            frames[0]
                .volume_receipt
                .as_ref()
                .is_some_and(|r| r.total_money() > 0.)
        );
        assert_eq!(frames[1].purchases.len(), 1);
        assert!(frames[1].purchases[0].accepted);
        assert_eq!(frames[3].purchases.len(), 1);
        assert!(frames[3].purchases[0].accepted);
        Recording {
            format: FORMAT,
            rules: RULE_VERSION,
            protocol: session::PROTOCOL,
            source: "unknown".into(),
            profile,
            values: b,
            initial,
            frames,
        }
    }
    #[test]
    fn e195_actual_receipts_guest_reconnect_and_first_mismatch() {
        let r = fixture();
        let bytes = r.encode().unwrap();
        assert_eq!(Recording::decode(&bytes).unwrap().encode().unwrap(), bytes);
        let mut got = Recording::decode(&bytes).unwrap();
        assert_eq!(run_detached(&got).unwrap(), None);
        got.frames[2].expected.wallet ^= 1;
        let d = run_detached(&got).unwrap().unwrap();
        assert_eq!((d.tick, d.component), (3, "wallet"));
        got.frames[0].expected.ice ^= 1;
        let d = run_detached(&got).unwrap().unwrap();
        assert_eq!((d.tick, d.component), (1, "depth/material/accounting"));
        println!(
            "E195 {} bytes, real volume+purchase receipts, guest disconnect/reconnect, first divergence tick 1",
            bytes.len()
        );
    }
    #[test]
    fn e195_invalid_version_input_and_live_world_are_rejected() {
        let mut r = fixture();
        r.rules += 1;
        assert!(r.encode().is_err());
        r.rules = RULE_VERSION;
        r.frames[0].tick = 3;
        assert!(r.encode().is_err());
        r.frames[0].tick = 1;
        let mut h = r.frames[0].hits[0];
        h.surface.shape = HitShape::Disc {
            center: DVec3::NAN,
            radius_m: 1.,
        };
        assert!(bounded_offer(&h, r.profile.radius_m).is_none());
        let mut bytes = r.encode().unwrap();
        bytes.push(0);
        assert!(Recording::decode(&bytes).is_err());
        assert!(Recording::decode(&bytes[..bytes.len() - 3]).is_err());
        assert!(replay_local(&World::new(), &bytes).is_err());
    }
}
