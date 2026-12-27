//! E104/E105: opt-in real deterministic native host/guest grove, saved host
//! and replacement guest. No replicated test-only DTO, planted model, balance
//! injection or guest-side depth mutation. The test only exchanges an input
//! candidate ID and camera directions in a private fresh harness directory.
use super::{Plan, actually_heat, choose_plan, scanner_buy, travel};
use crate::{
    balancing::Balancing,
    economy::ledger::Ledger,
    game::home_base::HomeBase,
    input::CameraMode,
    net::sync::{NetRequest, NetRequests, NetStatus},
    planet::{
        biomes::{Biome, BiomeSampler, NatureManifest},
        grid::PlanetGrid,
        ice::IceWorld,
        nature_view::{ReviewNatureState, review_candidate},
        regrowth::{
            Candidate, CandidateId, ExclusionZones, GrowthKind, GrowthStage, Habitat,
            RegrowthEvaluator, RegrowthSampler, ReviewGrowthSite,
        },
        volume_view::review_volume_surface_ready,
    },
    player::controller::LocalBody,
    session::{GameState, Players, Role, RoundInfo, SnapshotEpoch, types::*},
    shop::Inventory,
    world_origin::{MainCamera, WorldOrigin, render_translation},
};
use bevy::{
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};

const SEED: u64 = 42;
const PREFIX: &str = "volume:grove-pair:";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Seed,
    Host,
    Guest,
    ResumeHost,
    Rejoin,
}
impl Kind {
    fn parse(case: &str) -> Option<Self> {
        Some(match case.strip_prefix(PREFIX)? {
            "seed" => Self::Seed,
            "host" => Self::Host,
            "guest" => Self::Guest,
            "resume-host" => Self::ResumeHost,
            "rejoin" => Self::Rejoin,
            _ => return None,
        })
    }
    fn role(self) -> Role {
        match self {
            Self::Seed => Role::Solo,
            Self::Host | Self::ResumeHost => Role::Host,
            _ => Role::Guest,
        }
    }
    fn peer(self) -> bool {
        matches!(self, Self::Guest | Self::Rejoin)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Boot,
    AwaitBefore,
    Ground,
    GroundPng,
    Flight,
    FlightPng,
    GuestGone,
    Saving,
    Finished,
}
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spec {
    seed: u64,
    hex: HexId,
    id: CandidateId,
    selector: u64,
    direction: DVec3,
    host_rim: DVec3,
    guest_rim: DVec3,
}
fn bits(x: f64) -> String {
    format!("{:016x}", x.to_bits())
}
fn vector_bits(v: DVec3) -> String {
    format!("{},{},{}", bits(v.x), bits(v.y), bits(v.z))
}
fn unit(v: DVec3) -> bool {
    v.is_finite() && (v.length() - 1.0).abs() < 1e-8
}
impl Spec {
    fn encode(self) -> String {
        // ONLY immutable input identity and the independent review camera
        // directions. No expected ground position, model choice, ledger,
        // depth state, rendered result, or invite is in this file.
        format!(
            "{} {} {} {} {} {} {} {} {}\n",
            self.seed,
            self.hex.0,
            self.id.face,
            self.id.x,
            self.id.y,
            self.selector,
            vector_bits(self.direction),
            vector_bits(self.host_rim),
            vector_bits(self.guest_rim)
        )
    }
    fn decode(text: &str) -> Option<Self> {
        let mut words = text.split_whitespace();
        let seed = words.next()?.parse().ok()?;
        let hex = HexId(words.next()?.parse().ok()?);
        let id = CandidateId {
            face: words.next()?.parse().ok()?,
            x: words.next()?.parse().ok()?,
            y: words.next()?.parse().ok()?,
        };
        let selector = words.next()?.parse().ok()?;
        let mut vec = || -> Option<DVec3> {
            let mut xyz = words.next()?.split(',');
            // Decode once; exact IEEE bit strings preserve the canonical direction.
            let mut nums = [0.; 3];
            for n in &mut nums {
                *n = f64::from_bits(u64::from_str_radix(xyz.next()?, 16).ok()?);
            }
            if xyz.next().is_some() {
                return None;
            }
            Some(DVec3::from_array(nums))
        };
        let direction = vec()?;
        let host_rim = vec()?;
        let guest_rim = vec()?;
        if words.next().is_some()
            || seed != SEED
            || id.face >= 6
            || ![direction, host_rim, guest_rim].into_iter().all(unit)
        {
            return None;
        }
        Some(Self {
            seed,
            hex,
            id,
            selector,
            direction,
            host_rim,
            guest_rim,
        })
    }
    fn marker(self) -> String {
        format!(
            "{}:{}:{}:{}:{}",
            self.seed, self.hex.0, self.id.face, self.id.x, self.id.y
        )
    }
    fn rim(self, kind: Kind) -> DVec3 {
        if kind.peer() {
            self.guest_rim
        } else {
            self.host_rim
        }
    }
}
#[derive(Clone)]
struct Site {
    candidate: Candidate,
    biome: Biome,
    site: ReviewGrowthSite,
    key: String,
    habitat: Habitat,
}
#[derive(Resource)]
struct Pair {
    kind: Kind,
    phase: Phase,
    boot: Instant,
    root: PathBuf,
    png: PathBuf,
    plan: Option<Plan>,
    spec: Option<Spec>,
    site: Option<Site>,
    last_scan: u32,
    last_log: u32,
    stable: u8,
    stable_since: Option<Instant>,
    pending_capture: bool,
    capture_attempts: u8,
    last_capture: Option<Instant>,
    fingerprint: Option<String>,
    failed: bool,
}
impl Pair {
    fn go(&mut self, phase: Phase) {
        self.phase = phase;
        self.stable = 0;
        self.stable_since = None;
        self.capture_attempts = 0;
        self.last_capture = None;
    }
    fn file(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }
    fn ground_png(&self) -> PathBuf {
        self.png.with_file_name("view-ground.png")
    }
    fn host_view_marker(&self) -> &'static str {
        if matches!(self.kind, Kind::ResumeHost | Kind::Rejoin) {
            "resume-host-views.ready"
        } else {
            "host-views.ready"
        }
    }
    fn done_marker(&self) -> &'static str {
        if self.kind == Kind::Rejoin {
            "rejoin.done"
        } else {
            "guest.done"
        }
    }
}
fn allowed(kind: Kind, root: &Path) -> bool {
    let args = std::env::args()
        .skip(1)
        .filter(|a| a != "--volume")
        .collect::<Vec<_>>();
    match kind {
        Kind::Seed => args == ["--solo"] && crate::session::volume_requested(),
        Kind::Host | Kind::ResumeHost => {
            let name = if kind == Kind::Host {
                "seed42-empty.eis"
            } else {
                "cleared-grove.eis"
            };
            args.len() == 4
                && args[0] == "--load-save"
                && args[2] == "--host"
                && args[3] == "0"
                && !crate::session::volume_requested()
                && Path::new(&args[1])
                    .canonicalize()
                    .ok()
                    .zip(root.join(name).canonicalize().ok())
                    .is_some_and(|(a, b)| a == b)
        }
        _ => {
            args.len() == 3
                && args[0] == "--join"
                && !crate::session::volume_requested()
                && args[1]
                    .strip_prefix("127.0.0.1:")
                    .and_then(|p| p.parse::<u16>().ok())
                    .is_some_and(|p| p != 0)
        }
    }
}
pub(super) fn install(app: &mut App, case: &str) -> bool {
    if !case.starts_with(PREFIX) {
        return false;
    }
    let paths = (|| {
        let kind = Kind::parse(case)?;
        let root = PathBuf::from(std::env::var_os("EISPLANET_GROVE_PAIR_ROOT")?)
            .canonicalize()
            .ok()?;
        let png = PathBuf::from(std::env::var_os("EISPLANET_REVIEW_PNG")?);
        let parent = png.parent()?.canonicalize().ok()?;
        if !root.is_dir()
            || parent == root
            || !parent.starts_with(&root)
            || png.exists()
            || png.with_file_name("view-ground.png").exists()
            || !allowed(kind, &root)
            || std::env::var("EISPLANET_REVIEW_FRAMES").as_deref() != Ok("6000")
        {
            return None;
        }
        let empty = root.join("seed42-empty.eis");
        let cleared = root.join("cleared-grove.eis");
        let input = root.join("grove-input.txt");
        let before = root.join("guest-before.ready");
        let done = root.join("guest.done");
        let rejoin = root.join("rejoin.done");
        let valid = match kind {
            Kind::Seed => !empty.exists() && !cleared.exists() && !input.exists(),
            Kind::Host => {
                empty.is_file()
                    && !cleared.exists()
                    && !input.exists()
                    && !before.exists()
                    && !done.exists()
            }
            Kind::Guest => !before.exists() && !done.exists() && !cleared.exists(),
            Kind::ResumeHost | Kind::Rejoin => {
                cleared.is_file() && input.is_file() && done.is_file() && !rejoin.exists()
            }
        };
        valid.then_some((kind, root, png))
    })();
    let Some((kind, root, png)) = paths else {
        app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
            error!("GROVE_PAIR_FAILED unsafe/nonfresh paths or non-loopback args");
            exit.write(AppExit::error());
        });
        return true;
    };
    app.insert_resource(Pair {
        kind,
        phase: Phase::Boot,
        boot: Instant::now(),
        root,
        png,
        plan: None,
        spec: None,
        site: None,
        last_scan: 0,
        last_log: 0,
        stable: 0,
        stable_since: None,
        pending_capture: false,
        capture_attempts: 0,
        last_capture: None,
        fingerprint: None,
        failed: false,
    });
    true
}
fn write_fresh(path: &Path, text: &str) -> Result<(), String> {
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(path)
        .map_err(|e| e.to_string())?;
    f.write_all(text.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())
}
fn marker_ready(path: &Path, spec: Spec) -> bool {
    fs::read_to_string(path).is_ok_and(|s| s.trim() == spec.marker())
}
fn read_spec(path: &Path) -> Option<Spec> {
    fs::read_to_string(path).ok().and_then(|s| Spec::decode(&s))
}
fn connected(world: &World) -> bool {
    [PlayerId::HOST, PlayerId::GUEST].into_iter().all(|id| {
        world
            .resource::<Players>()
            .get(id)
            .is_some_and(|p| p.connected)
    }) && *world.resource::<NetStatus>() == NetStatus::Connected
}
fn independent_site(world: &World, spec: Spec) -> Result<Site, String> {
    let grid = world.resource::<PlanetGrid>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("actual volume missing")?;
    if v.profile.seed.0 != spec.seed
        || spec.hex.0 as usize >= grid.len()
        || grid.hex_at(spec.direction) != spec.hex
    {
        return Err("frozen host profile or candidate field mismatch".into());
    }
    let sampler = RegrowthSampler::new(
        v.profile.seed.decoration(),
        grid.radius(),
        v.profile.strata.bewuchs.clone(),
    )?;
    let c = sampler
        .candidates(grid, spec.hex)?
        .into_iter()
        .find(|c| c.id == spec.id)
        .ok_or("candidate absent from independent generated field")?;
    if c.selector != spec.selector || c.direction != spec.direction {
        return Err("independent candidate selector/direction mismatch".into());
    }
    let biome = BiomeSampler::new(&v.profile, &v.profile.strata.biome)?;
    let relief = v
        .relief
        .sample(c.direction)
        .ok_or("candidate relief missing")?;
    let weights = biome.weights(&relief);
    let region = weights.choose(c.selector);
    let hw = biome.habitat(&weights);
    let manifest = world.resource::<NatureManifest>();
    let model = |k| manifest.variant(k, region, c.selector);
    let habitat = Habitat {
        weights: hw.kinds,
        density: hw.density,
        clear_radius_m: std::array::from_fn(|i| model(i).footprint_radius_m),
        heights_m: std::array::from_fn(|i| model(i).height_m),
    };
    let evaluator = RegrowthEvaluator::new(grid, v, Some(world.resource::<HomeBase>()), &sampler);
    let site = evaluator
        .review_site(c, habitat, &ExclusionZones::default())?
        .ok_or("independent legal grove site missing")?;
    let key = model(site.kind.index()).key.clone();
    if region != Biome::Conifer || site.kind != GrowthKind::Tree || !key.starts_with("pine_") {
        return Err("actual generated candidate is not the selected conifer tree".into());
    }
    Ok(Site {
        candidate: c,
        site,
        biome: region,
        key,
        habitat,
    })
}
fn target(site: &Site) -> DVec3 {
    site.site.ground_pos + site.candidate.direction * (site.site.model_height_m * 0.45).max(0.35)
}
fn ground_pose(world: &World, dir: DVec3, site: &Site) -> Result<PlayerPose, String> {
    let grid = world.resource::<PlanetGrid>();
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("ground volume missing")?;
    let feet = dir
        * v.outer_radius(grid, dir)
            .ok_or("rim outer radius missing")?;
    let eye = feet + dir * world.resource::<Balancing>().bewegung.augenhoehe_m;
    Ok(PlayerPose {
        pos: feet,
        look: (target(site) - eye).normalize(),
    })
}
fn local_ground(world: &mut World, kind: Kind, spec: Spec, site: &Site) -> Result<bool, String> {
    let id = if kind.peer() {
        PlayerId::GUEST
    } else {
        PlayerId::HOST
    };
    let Some(actor) = world.resource::<Players>().get(id) else {
        return Ok(false);
    };
    let dir = spec.rim(kind);
    let r = world.resource::<PlanetGrid>().radius();
    if actor.pose.pos.normalize_or_zero().distance(dir) * r > 0.6 || actor.vehicle.is_some() {
        return Ok(false);
    }
    let actual = actor.pose.pos;
    let accurate = ground_pose(world, dir, site)?;
    if actual.distance(accurate.pos) > 0.25 {
        return Ok(false);
    }
    let eye = actual + actual.normalize() * world.resource::<Balancing>().bewegung.augenhoehe_m;
    let pose = PlayerPose {
        pos: actual,
        look: (target(site) - eye).normalize(),
    };
    let epoch = world.resource::<SnapshotEpoch>().0;
    *world.resource_mut::<CameraMode>() = CameraMode::Walk;
    // Presentation only; guests never replace their authoritative Players resource.
    world.resource_mut::<LocalBody>().review_snap(pose, epoch);
    Ok(true)
}
fn seed(world: &mut World, p: &mut Pair) -> Result<(), String> {
    if p.phase != Phase::Boot {
        return Ok(());
    }
    if world.resource::<RoundInfo>().seed != SEED {
        crate::session::begin_new_solo(world, SEED)?;
        return Ok(());
    }
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("seed volume missing")?;
    if v.removed_m3() != 0.0
        || world.resource::<Ledger>().earned != 0.0
        || v.accounting.last_seq().is_some()
    {
        return Err("seed fixture is not unmodified".into());
    }
    let path = p.file("seed42-empty.eis");
    if path.exists() {
        return Err("seed file already exists".into());
    }
    info!("GROVE_PAIR_SEED seed={SEED} unmodified=true actual_save_request=true");
    world
        .resource_mut::<NetRequests>()
        .0
        .push(NetRequest::Save {
            path: Some(path),
            exit_after: true,
        });
    p.go(Phase::Saving);
    Ok(())
}
fn setup_host(world: &mut World, p: &mut Pair) -> Result<(), String> {
    let v = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("fresh host volume missing")?;
    if v.profile.seed.0 != SEED
        || v.removed_m3() != 0.0
        || world.resource::<Ledger>().earned != 0.0
        || v.accounting.last_seq().is_some()
    {
        return Err("host not loaded from real unmodified seed42 save".into());
    }
    let plan = choose_plan(world, "volume:grove")?;
    let grove = plan.grove.ok_or("actual grove target missing")?;
    let direction = grove.candidate.direction;
    let host_rim = plan.ground_cam.normalize();
    let approach = (host_rim - direction * host_rim.dot(direction))
        .normalize_or(direction.any_orthonormal_vector());
    let side = direction.cross(approach).normalize();
    let guest_approach = (approach * 0.7071067811865476 + side * 0.7071067811865476).normalize();
    let guest_rim = travel(
        direction,
        guest_approach,
        plan.clearing_radius + 0.65,
        world.resource::<PlanetGrid>().radius(),
    );
    let spec = Spec {
        seed: SEED,
        hex: grove.candidate.hex,
        id: grove.candidate.id,
        selector: grove.candidate.selector,
        direction,
        host_rim,
        guest_rim,
    };
    let site = independent_site(world, spec)?;
    if site.site.ground_pos != grove.site.ground_pos || site.site.scale != grove.site.scale {
        return Err("planned and independent host candidate differ".into());
    }
    let host_pose = ground_pose(world, host_rim, &site)?;
    let guest_pose = ground_pose(world, guest_rim, &site)?;
    let eye = world.resource::<Balancing>().bewegung.augenhoehe_m;
    {
        let mut actors = world.resource_mut::<Players>();
        for (id, pose) in [(PlayerId::HOST, host_pose), (PlayerId::GUEST, guest_pose)] {
            let actor = actors.get_mut(id).ok_or("actual connected actor missing")?;
            actor.pose = pose;
            actor.motion.reset();
            actor.using_tool = false;
            actor.vehicle = None;
            actor.aim_from = pose.pos + pose.pos.normalize() * eye;
            actor.aim = pose.look;
        }
    }
    local_ground(world, Kind::Host, spec, &site)?;
    write_fresh(&p.file("grove-input.txt"), &spec.encode())?;
    info!(
        "GROVE_PAIR_PLAN seed={SEED} candidate={} model={} anchor={:?} real_initial_rim_placements=true",
        spec.marker(),
        site.key,
        site.site.ground_pos
    );
    p.plan = Some(plan);
    p.spec = Some(spec);
    p.site = Some(site);
    p.go(Phase::AwaitBefore);
    Ok(())
}
fn receive_input(world: &mut World, p: &mut Pair) -> Result<bool, String> {
    if p.spec.is_none() {
        let Some(spec) = read_spec(&p.file("grove-input.txt")) else {
            return Ok(false);
        };
        let site = independent_site(world, spec)?;
        p.spec = Some(spec);
        p.site = Some(site);
    }
    local_ground(world, p.kind, p.spec.unwrap(), p.site.as_ref().unwrap())
}
fn before_guest(world: &mut World, p: &mut Pair) -> Result<(), String> {
    if !connected(world) || !receive_input(world, p)? {
        return Ok(());
    }
    let (spec, site) = (p.spec.unwrap(), p.site.as_ref().unwrap());
    let v = world.resource::<IceWorld>().volume().unwrap();
    let actual = v.sample(world.resource::<PlanetGrid>(), site.candidate.direction)?;
    if actual.remaining_m <= 0.24
        || v.removed_m3() != 0.0
        || world.resource::<Ledger>().earned != 0.0
        || review_candidate(world, spec.id).is_some_and(|s| s.growth.stage == GrowthStage::Released)
    {
        return Err(
            "guest did not independently observe unthawed seed candidate before heat".into(),
        );
    }
    info!(
        "GROVE_PAIR_BEFORE kind=Guest seed={SEED} candidate={} model={} remaining_m={:.9} no_released_model=true",
        spec.marker(),
        site.key,
        actual.remaining_m
    );
    write_fresh(&p.file("guest-before.ready"), &spec.marker())?;
    p.go(Phase::Ground);
    Ok(())
}
fn after_host_heat(world: &mut World, p: &mut Pair) -> Result<(), String> {
    let spec = p.spec.ok_or("missing candidate input")?;
    if !connected(world) || !marker_ready(&p.file("guest-before.ready"), spec) {
        return Ok(());
    }
    let plan = p.plan.ok_or("missing real heat plan")?;
    actually_heat(world, plan, false)?;
    actually_heat(world, plan, true)?;
    let v = world.resource::<IceWorld>().volume().unwrap();
    let ledger = world.resource::<Ledger>();
    if v.accounting.last_seq().is_none() || v.removed_m3() <= 0.0 || ledger.earned <= 0.0 {
        return Err("real grove/trench produced no authoritative receipt".into());
    }
    info!(
        "GROVE_PAIR_REAL_HEAT seed={SEED} candidate={} receipt={:?} removed_m3={:.9} earned={:.9} money={:.9} no_test_money=true",
        spec.marker(),
        v.accounting.last_seq(),
        v.removed_m3(),
        ledger.earned,
        ledger.money
    );
    p.go(Phase::Ground);
    Ok(())
}
fn ready_camera(world: &mut World, site: &Site) -> bool {
    let origin = world.resource::<WorldOrigin>().0;
    let (eye, local_eye, viewport) = {
        let mut q =
            world.query_filtered::<(&Camera, &Transform, &GlobalTransform), With<MainCamera>>();
        let Ok((cam, local, gt)) = q.single(world) else {
            return false;
        };
        let size = cam.logical_viewport_size();
        let in_frame = |point: DVec3| {
            size.is_some_and(|s| {
                cam.world_to_viewport(gt, (point - origin).as_vec3())
                    .is_ok_and(|p| {
                        p.is_finite() && p.x >= 0.0 && p.x <= s.x && p.y >= 0.0 && p.y <= s.y
                    })
            })
        };
        let mid = target(site);
        let crown =
            site.site.ground_pos + site.candidate.direction * site.site.model_height_m * 0.85;
        (
            origin + gt.translation().as_dvec3(),
            origin + local.translation.as_dvec3(),
            in_frame(mid) && in_frame(crown),
        )
    };
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume().unwrap();
    eye.is_finite()
        && eye.distance(local_eye) < 0.5
        && viewport
        && v.outer_radius(grid, eye)
            .is_some_and(|ground| eye.length() > ground + 0.25)
        && review_volume_surface_ready(world, grid.hex_at(eye))
        && review_volume_surface_ready(world, site.candidate.hex)
}
fn verified_model(
    world: &World,
    site: &Site,
    actual: &ReviewNatureState,
) -> Result<String, String> {
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume().unwrap();
    let sampler = RegrowthSampler::new(
        v.profile.seed.decoration(),
        grid.radius(),
        v.profile.strata.bewuchs.clone(),
    )?;
    let mut evaluator =
        RegrowthEvaluator::new(grid, v, Some(world.resource::<HomeBase>()), &sampler);
    let release = evaluator
        .evaluate(site.candidate, site.habitat, &ExclusionZones::default())?
        .ok_or("no independently evaluated release")?;
    if release.stage != GrowthStage::Released
        || release != actual.growth
        || actual.model_key != site.key
        || actual.biome != site.biome
        || actual.mesh_parts == 0
        || !actual.inherited_visible
        || release.ground_pos != site.site.ground_pos
        || release.scale != site.site.scale
        || v.sample(grid, site.candidate.direction)?.remaining_m != 0.0
    {
        return Err("real independently evaluated released tree and rendered model differ".into());
    }
    let ledger = world.resource::<Ledger>();
    let seq = v
        .accounting
        .last_seq()
        .filter(|s| *s > 0)
        .ok_or("missing actual heat receipt")?;
    let scanner = crate::ui::ice_scanner::level(world.resource::<Inventory>());
    if scanner < 4 || !ledger.money.is_finite() || ledger.earned <= 0.0 {
        return Err("scanner purchases from real earned ledger missing".into());
    }
    Ok(format!(
        "{}:{}:{}:{}:{}|{}|{:016x}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        v.profile.seed.0,
        site.candidate.hex.0,
        site.candidate.id.face,
        site.candidate.id.x,
        site.candidate.id.y,
        actual.model_key,
        site.candidate.selector,
        vector_bits(release.ground_pos),
        vector_bits(release.normal),
        bits(release.yaw_rad),
        bits(release.scale),
        bits(release.clearance_radius_m),
        seq,
        bits(ledger.money),
        bits(ledger.earned),
        bits(v.removed_m3()),
        ledger.completed,
        scanner
    ))
}
fn picture_ready(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| m.len() > 1024)
}
// Actual rendered lower-side strips: deliberately avoid the HUD, center tree
// and top toast list. In the first genuine rejoin run CPU mesh/model readiness
// was true but the ground PNG was starfield with floating tree/rock. Observed
// ground coverage of valid real scenes 87.6–100%, invalid rejoin 1.7/8.9%.
// This review-only conservative classifier never changes game lighting or mesh.
fn rendered_ground(w: u32, h: u32, mut rgb: impl FnMut(u32, u32) -> [u8; 3]) -> (f64, f64) {
    if w < 320 || h < 180 {
        return (0., 0.);
    }
    let mut total = [0u32; 2];
    let mut soil = [0u32; 2];
    for (i, (a, b)) in [(32, 45), (55, 68)].into_iter().enumerate() {
        for y in (h * 62 / 100..h * 83 / 100).step_by(4) {
            for x in (w * a / 100..w * b / 100).step_by(4) {
                let [r, g, b] = rgb(x, y);
                total[i] += 1;
                if r >= 21 && g >= 31 && b.saturating_sub(r) <= 28 && b.saturating_sub(g) <= 21 {
                    soil[i] += 1;
                }
            }
        }
    }
    (
        soil[0] as f64 / total[0].max(1) as f64,
        soil[1] as f64 / total[1].max(1) as f64,
    )
}
fn shot(
    world: &mut World,
    p: &mut Pair,
    flight: bool,
    record: String,
    fingerprint: String,
) -> Result<(), String> {
    if p.pending_capture {
        return Ok(());
    }
    if p.capture_attempts >= 6 {
        return Err("six actual render attempts failed ground-pixel verification".into());
    }
    if p.last_capture
        .is_some_and(|t| t.elapsed().as_secs_f64() < 0.45)
    {
        return Ok(());
    }
    p.capture_attempts += 1;
    p.last_capture = Some(Instant::now());
    p.pending_capture = true;
    let attempt = p.capture_attempts;
    let path = if flight {
        p.png.clone()
    } else {
        p.ground_png()
    };
    let label = if flight { "flight" } else { "ground" };
    let rejected = p
        .png
        .with_file_name(format!("view-{label}-rejected-{attempt}.png"));
    if path.exists() || rejected.exists() {
        return Err("review screenshot path already exists".into());
    }
    world.spawn(Screenshot::primary_window()).observe(move|shot:On<ScreenshotCaptured>,mut pair:ResMut<Pair>,mut exit:MessageWriter<AppExit>|{
        pair.pending_capture=false;
        let Ok(img)=shot.image.clone().try_into_dynamic() else {pair.failed=true;error!("GROVE_PAIR_FAILED cannot decode actual renderer screenshot");exit.write(AppExit::error());return;};
        let rgb=img.to_rgb8();let (w,h)=rgb.dimensions();let (left,right)=rendered_ground(w,h,|x,y|rgb.get_pixel(x,y).0);
        let pass=left>=0.60 && right>=0.60 && pair.phase==if flight{Phase::Flight}else{Phase::Ground};
        let dest=if pass{&path}else{&rejected};
        if dest.exists() || rgb.save(dest).is_err(){pair.failed=true;error!("GROVE_PAIR_FAILED cannot write actual renderer screenshot");exit.write(AppExit::error());return;}
        info!("GROVE_PAIR_RENDER_FRAME kind={:?} view={label} attempt={attempt} left_ground={left:.4} right_ground={right:.4} accepted={pass}",pair.kind);
        if pass {
            // Exactly one observation per accepted actual rendered view. All
            // failed original renderer captures remain separate diagnostics.
            if pair.fingerprint.as_ref().is_some_and(|old|old!=&fingerprint){pair.failed=true;error!("GROVE_PAIR_FAILED fingerprint changed before renderer completed capture");exit.write(AppExit::error());return;}
            pair.fingerprint=Some(fingerprint.clone());
            info!("{record} rendered_ground=true left_ground={left:.4} right_ground={right:.4}");
            pair.go(if flight{Phase::FlightPng}else{Phase::GroundPng});
        }
    });
    Ok(())
}
fn place_flight(world: &mut World, spec: Spec, kind: Kind, site: &Site) -> Result<(), String> {
    let c = site.candidate.direction;
    let h = (spec.rim(kind) - c * spec.rim(kind).dot(c)).normalize_or(c.any_orthonormal_vector());
    let grid = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume().unwrap();
    let dir = travel(c, h, 14.5, grid.radius());
    let eye = dir
        * (v.outer_radius(grid, dir)
            .ok_or("actual flight surface missing")?
            + 7.0);
    let origin = world.resource::<WorldOrigin>().0;
    *world.resource_mut::<CameraMode>() = CameraMode::Fly;
    let mut q = world.query_filtered::<&mut Transform, With<MainCamera>>();
    let mut cam = q.single_mut(world).map_err(|_| "main camera missing")?;
    *cam = Transform::from_translation(render_translation(eye, origin))
        .looking_at(render_translation(target(site), origin), dir.as_vec3());
    Ok(())
}
fn observe(world: &mut World, p: &mut Pair, frame: u32, flight: bool) -> Result<(), String> {
    let (spec, site) = (
        p.spec.ok_or("no actual candidate input")?,
        p.site.as_ref().ok_or("no actual independent site")?,
    );
    let v = world.resource::<IceWorld>().volume().unwrap();
    let purchased = crate::ui::ice_scanner::level(world.resource::<Inventory>()) >= 4;
    if p.kind == Kind::Host && !purchased && frame.saturating_sub(p.last_scan) >= 30 {
        p.last_scan = frame;
        scanner_buy(world, frame);
        return Ok(());
    }
    if !purchased || v.accounting.last_seq().is_none() || p.pending_capture {
        return Ok(());
    }
    let model = review_candidate(world, spec.id);
    // Leave the actual HUD and 5s notifications untouched. Wait until
    // their real entities expire: load path toasts must not enter proof PNGs
    // and stacked Scanner notices should not obscure the tree crown.
    let ready = model.as_ref().is_some_and(|s| {
        s.growth.stage == GrowthStage::Released && s.mesh_parts > 0 && s.inherited_visible
    }) && ready_camera(world, site)
        && crate::ui::hud::review_toasts_clear(world);
    if !ready {
        p.stable = 0;
        p.stable_since = None;
        if frame.saturating_sub(p.last_log) >= 90 {
            p.last_log = frame;
            info!(
                "GROVE_PAIR_WAIT kind={:?} flight={flight} released_model={:?} frame={frame}",
                p.kind,
                model
                    .as_ref()
                    .map(|m| (m.growth.stage, m.mesh_parts, m.inherited_visible))
            );
        }
        return Ok(());
    }
    p.stable = p.stable.saturating_add(1);
    if p.stable < 12
        || p.stable_since
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs_f64()
            < 0.6
    {
        return Ok(());
    }
    let actual = model.unwrap();
    let fingerprint = verified_model(world, site, &actual)?;
    if let Some(old) = p.fingerprint.as_ref() {
        if *old != fingerprint {
            return Err("receipt/wallet/model/anchor changed between views".into());
        }
    }
    let ledger = world.resource::<Ledger>();
    let v = world.resource::<IceWorld>().volume().unwrap();
    let record = format!(
        "GROVE_PAIR_OBSERVATION kind={:?} view={} fingerprint={} actual_id={:?} model={} stage={:?} ground={:?} scale={:.9} receipt={:?} money={:.9} earned={:.9} removed_m3={:.9} mesh_parts={} inherited_visible={} camera_detail=true frame={frame}",
        p.kind,
        if flight { "flight" } else { "ground" },
        fingerprint,
        actual.growth.candidate.id,
        actual.model_key,
        actual.growth.stage,
        actual.growth.ground_pos,
        actual.growth.scale,
        v.accounting.last_seq(),
        ledger.money,
        ledger.earned,
        v.removed_m3(),
        actual.mesh_parts,
        actual.inherited_visible
    );
    shot(world, p, flight, record, fingerprint)?;
    Ok(())
}
fn step(world: &mut World, p: &mut Pair, frame: u32) -> Result<(), String> {
    if p.kind == Kind::Seed {
        return seed(world, p);
    }
    match p.phase {
        Phase::Boot => match p.kind {
            Kind::Host => {
                if connected(world) {
                    setup_host(world, p)?;
                }
            }
            Kind::Guest => before_guest(world, p)?,
            Kind::ResumeHost | Kind::Rejoin => {
                if connected(world) && receive_input(world, p)? {
                    p.go(Phase::Ground);
                }
            }
            Kind::Seed => unreachable!(),
        },
        Phase::AwaitBefore => after_host_heat(world, p)?,
        Phase::Ground => observe(world, p, frame, false)?,
        Phase::GroundPng => {
            if picture_ready(&p.ground_png()) {
                place_flight(world, p.spec.unwrap(), p.kind, p.site.as_ref().unwrap())?;
                p.go(Phase::Flight);
            }
        }
        Phase::Flight => observe(world, p, frame, true)?,
        Phase::FlightPng => {
            if picture_ready(&p.png) {
                if p.kind.peer() {
                    // Host may have taken more time to clear its real load or
                    // scanner toasts. Do not disconnect while its PNGs are pending.
                    if !marker_ready(&p.file(p.host_view_marker()), p.spec.unwrap()) {
                        return Ok(());
                    }
                    write_fresh(&p.file(p.done_marker()), &p.spec.unwrap().marker())?;
                    info!(
                        "GROVE_PAIR_COMPLETE kind={:?} real_ground_and_flight=true",
                        p.kind
                    );
                    p.go(Phase::Finished);
                    world.write_message(AppExit::Success);
                } else {
                    write_fresh(&p.file(p.host_view_marker()), &p.spec.unwrap().marker())?;
                    p.go(Phase::GuestGone);
                }
            }
        }
        Phase::GuestGone => {
            if !connected(world)
                && marker_ready(
                    &p.file(if p.kind == Kind::Host {
                        "guest.done"
                    } else {
                        "rejoin.done"
                    }),
                    p.spec.unwrap(),
                )
            {
                if p.kind == Kind::Host {
                    let path = p.file("cleared-grove.eis");
                    if path.exists() {
                        return Err("grove save already exists".into());
                    }
                    info!(
                        "GROVE_PAIR_COMPLETE kind=Host real_ground_and_flight=true actual_save_request=true after_guest_disconnect=true"
                    );
                    world
                        .resource_mut::<NetRequests>()
                        .0
                        .push(NetRequest::Save {
                            path: Some(path),
                            exit_after: true,
                        });
                    p.go(Phase::Saving);
                } else {
                    info!(
                        "GROVE_PAIR_COMPLETE kind=ResumeHost real_ground_and_flight=true after_guest_disconnect=true"
                    );
                    p.go(Phase::Finished);
                    world.write_message(AppExit::Success);
                }
            }
        }
        Phase::Saving | Phase::Finished => {}
    }
    Ok(())
}
pub(super) fn frame(world: &mut World, frame: u32, case: &str) -> bool {
    if !case.starts_with(PREFIX) {
        return false;
    }
    if !world.contains_resource::<Pair>() {
        return true;
    }
    world.resource_scope(|world, mut p: Mut<Pair>| {
        if p.failed {
            return;
        }
        if p.boot.elapsed().as_secs_f64() > 85.0 || frame > 5400 {
            p.failed = true;
            error!(
                "GROVE_PAIR_FAILED timeout kind={:?} phase={:?}",
                p.kind, p.phase
            );
            world.write_message(AppExit::error());
            return;
        }
        if frame < 20
            || *world.resource::<State<GameState>>().get() != GameState::Playing
            || *world.resource::<Role>() != p.kind.role()
        {
            return;
        }
        // Optional recorder handshake is only for the exact isolated process.
        // No fixture actions or captures before its native loopback is ready.
        if p.kind != Kind::Seed
            && std::env::var_os("EISPLANET_REVIEW_AUDIO_READY")
                .is_some_and(|path| !PathBuf::from(path).is_file())
        {
            return;
        }
        if let Err(e) = step(world, &mut p, frame) {
            p.failed = true;
            error!(
                "GROVE_PAIR_FAILED kind={:?} phase={:?}: {e}",
                p.kind, p.phase
            );
            world.write_message(AppExit::error());
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grove_renderer_guard_distinguishes_starfield_from_actual_ground() {
        assert_eq!(rendered_ground(1280, 720, |_, _| [25, 30, 55]), (0., 0.));
        assert_eq!(rendered_ground(1280, 720, |_, _| [104, 105, 107]), (1., 1.));
        assert_eq!(
            rendered_ground(1280, 720, |x, _| if x < 640 {
                [103, 105, 107]
            } else {
                [25, 30, 55]
            }),
            (1., 0.)
        );
    }
    #[test]
    fn input_roundtrips_exact_direction_and_contains_no_result() {
        let s = Spec {
            seed: SEED,
            hex: HexId(852),
            id: CandidateId {
                face: 4,
                x: 668,
                y: 1157,
            },
            selector: 7,
            direction: DVec3::Y,
            host_rim: DVec3::new(0.1, 1.0, 0.0).normalize(),
            guest_rim: DVec3::new(0.0, 1.0, 0.1).normalize(),
        };
        assert_eq!(Spec::decode(&s.encode()), Some(s));
        assert!(Spec::decode(&(s.encode() + " unexpected")).is_none());
        let mut bad = s;
        bad.direction = DVec3::ZERO;
        assert!(Spec::decode(&bad.encode()).is_none());
    }

    #[test]
    fn real_seed42_pair_input_and_grove_trench_independently_release_same_tree() {
        use crate::{
            balancing::strata::WorldSeed, planet::volume_round::VolumeRound, session::LocalPlayer,
        };
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(SEED), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut ice = IceWorld::new(&grid, profile.abschluss_prozent);
        ice.install_volume(VolumeRound::new(profile, &grid, &home).unwrap());
        let mut world = World::new();
        world.insert_resource(values);
        world.insert_resource(grid);
        world.insert_resource(home);
        world.insert_resource(ice);
        world.insert_resource(
            NatureManifest::parse(include_str!("../assets/nature/manifest.toml")).unwrap(),
        );
        world.insert_resource(Ledger::default());
        world.insert_resource(LocalPlayer(PlayerId::HOST));
        let plan = choose_plan(&world, "volume:grove").unwrap();
        let grove = plan.grove.unwrap();
        let spec = Spec {
            seed: SEED,
            hex: grove.candidate.hex,
            id: grove.candidate.id,
            selector: grove.candidate.selector,
            direction: grove.candidate.direction,
            host_rim: plan.ground_cam.normalize(),
            guest_rim: plan.ground_cam.normalize(),
        };
        let independently =
            independent_site(&world, Spec::decode(&spec.encode()).unwrap()).unwrap();
        assert_eq!(independently.candidate, grove.candidate);
        assert_eq!(independently.site.ground_pos, grove.site.ground_pos);
        actually_heat(&mut world, plan, false).unwrap();
        actually_heat(&mut world, plan, true).unwrap();
        let after = independent_site(&world, spec).unwrap();
        let grid = world.resource::<PlanetGrid>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        let sampler = RegrowthSampler::new(
            v.profile.seed.decoration(),
            grid.radius(),
            v.profile.strata.bewuchs.clone(),
        )
        .unwrap();
        let mut evaluator =
            RegrowthEvaluator::new(grid, v, Some(world.resource::<HomeBase>()), &sampler);
        let release = evaluator
            .evaluate(after.candidate, after.habitat, &ExclusionZones::default())
            .unwrap()
            .unwrap();
        assert_eq!(release.stage, GrowthStage::Released);
        assert_eq!(release.ground_pos, independently.site.ground_pos);
        assert_eq!(release.scale, independently.site.scale);
        assert_eq!(after.key, independently.key);
        assert!(v.accounting.last_seq().is_some());
        assert!(world.resource::<Ledger>().earned > 0.0);
    }
}
