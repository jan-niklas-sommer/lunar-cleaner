//! E126 native proof, guarded by a fresh E234 Sandbox lease. Deliberately
//! invokes the actual ordinary campaign sky and existing virtual game actions.
//! No new solar/weather state, camera, fabricated terrain or save mutation.
use super::{CampaignDaylight, DaylightCycle};
use crate::{
    balancing::{
        freeplay::{Edit, FreeplayDraft},
        strata::WorldSeed,
    },
    game::{
        home_base::HomeBase,
        sandbox::{self, ReceiptKind, Request, SandboxReplica},
    },
    input::{CameraMode, InputMode},
    net::sync::NetStatus,
    palette::SunKey,
    planet::{grid::PlanetGrid, ice::IceWorld, volume_view::review_volume_surface_ready},
    session::{
        FrozenCampaignProfile, GameState, LocalPlayer, LocalRoundPlan, Outbox, Players, Role,
        SnapshotEpoch,
        mode::{ModeRecord, WorldMode},
        types::{ActionKind, HexId, PlayerId, VehicleId},
    },
    studio::{
        StudioInputs, StudioSet,
        sky::{PaintedSky, SkyPresentation},
    },
    test_world::{self, Mode},
    vehicles::{
        fleet::{Driver, Fleet, VehicleKind},
        terrain_contact::{ContactSurface, VolumeContact},
    },
    world_origin::MainCamera,
};
use bevy::{
    app::AppExit,
    camera::Exposure,
    input::{
        ButtonState, InputSystems,
        keyboard::{Key, KeyboardInput},
    },
    math::DVec3,
    prelude::*,
    render::view::screenshot::{Screenshot, ScreenshotCaptured},
    window::PrimaryWindow,
};
use serde::Serialize;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};

const FLAG: &str = "EISPLANET_E126_NATIVE";
const COMMIT: &str = "EISPLANET_E126_NATIVE_COMMIT";
const SEED: u64 = 42;
// A real *frozen* E157 setting for this disposable review world, otherwise
// the normal 720-second day would require much longer GPU occupation. Time
// still advances with the real fixed simulation; never set simulation_tick.
const SECONDS: f64 = 48.;
const MAX_SECONDS: f64 = 360.;
const STAGE_SECONDS: f64 = 115.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Site {
    Station,
    Equator,
    South,
    North,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shot {
    StationDay,
    StationNight,
    Dawn,
    Noon,
    Dusk,
    Midnight,
    DriveNight,
    SouthA,
    SouthB,
    NorthA,
    NorthB,
}
impl Shot {
    fn name(self) -> &'static str {
        match self {
            Self::StationDay => "01-station-day",
            Self::StationNight => "02-station-night",
            Self::Dawn => "03-equator-dawn",
            Self::Noon => "04-equator-noon",
            Self::Dusk => "05-equator-dusk",
            Self::Midnight => "06-equator-midnight",
            Self::DriveNight => "07-equator-real-drive-night",
            Self::SouthA => "08-south-polar-night-a",
            Self::SouthB => "09-south-polar-night-b",
            Self::NorthA => "10-north-polar-day-a",
            Self::NorthB => "11-north-polar-day-b",
        }
    }
    fn site(self) -> Site {
        match self {
            Self::StationDay | Self::StationNight => Site::Station,
            Self::Dawn | Self::Noon | Self::Dusk | Self::Midnight | Self::DriveNight => {
                Site::Equator
            }
            Self::SouthA | Self::SouthB => Site::South,
            Self::NorthA | Self::NorthB => Site::North,
        }
    }
    fn accepts(self, d: &CampaignDaylight) -> bool {
        let local = d.observer.local_phase;
        let global = d.instant.phase;
        let e = d.observer.sky.sun_elevation_deg;
        let lat = d.observer.sky.latitude_deg;
        let night = d.observer.painted.night;
        match self {
            Self::StationDay => d.station_factor < 0.44 && e > 5.,
            Self::StationNight => d.station_factor > 0.94 && night > 0.8,
            Self::Dawn => {
                lat.abs() < 5. && (0.20..0.30).contains(&local) && (-15.0..5.0).contains(&e)
            }
            Self::Noon => lat.abs() < 5. && (0.40..0.60).contains(&local) && e > 48.,
            Self::Dusk => {
                lat.abs() < 5. && (0.70..0.80).contains(&local) && (-15.0..5.0).contains(&e)
            }
            Self::Midnight | Self::DriveNight => {
                lat.abs() < 5. && !(0.08..0.92).contains(&local) && night > 0.99
            }
            Self::SouthA => lat < -80. && night > 0.99 && (0.10..0.24).contains(&global),
            Self::SouthB => lat < -80. && night > 0.99 && (0.57..0.72).contains(&global),
            Self::NorthA => lat > 80. && night < 0.01 && (0.10..0.24).contains(&global),
            Self::NorthB => lat > 80. && night < 0.01 && (0.57..0.72).contains(&global),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Start,
    WaitRound,
    Capture(Shot),
    Teleport {
        site: Site,
        hex: HexId,
        previous: Option<u32>,
    },
    SpawnVehicle {
        previous: Option<u32>,
    },
    Seat(VehicleId),
    Drive(VehicleId),
    Exit(VehicleId),
    Finished,
}
#[derive(Serialize, Clone, Debug)]
struct FrameRecord {
    tick: u64,
    global_phase: f64,
    local_phase: f64,
    latitude: f32,
    elevation: f32,
    night: f32,
    cloud: f32,
    orbit: f32,
    sun: [f64; 3],
    camera: [f64; 3],
    hex: u32,
    solar_lux: f32,
    ambient: f32,
    exposure: f32,
    station_factor: f32,
    vehicle: Option<u32>,
    speed_m_s: Option<f64>,
    station_lamp_ratios: Vec<f32>,
}
#[derive(Serialize, Clone, Debug)]
struct Proof {
    shot: &'static str,
    request: FrameRecord,
    callback: FrameRecord,
    width: u32,
    height: u32,
    low: u8,
    high: u8,
    nonblack_fraction: f32,
}
#[derive(Resource)]
struct Review {
    root: PathBuf,
    proof: PathBuf,
    commit: String,
    stage: Stage,
    started: Instant,
    since: Instant,
    epoch: Option<u64>,
    world: Option<crate::session::mode::WorldId>,
    site: Option<(Site, HexId)>,
    pending: Option<(Shot, FrameRecord)>,
    result: Option<Result<Proof, String>>,
    accepted: Vec<Proof>,
    held: bool,
    drive_start: Option<DVec3>,
    last_tick: Option<u64>,
    done: bool,
}
impl Review {
    fn next(&mut self, stage: Stage) {
        self.stage = stage;
        self.since = Instant::now();
        self.pending = None;
        self.result = None;
    }
}
fn absent(p: &Path) -> bool {
    matches!(fs::symlink_metadata(p),Err(e) if e.kind()==std::io::ErrorKind::NotFound)
}
fn plain_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| {
        if !m.is_dir() || m.file_type().is_symlink() {
            return false;
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return false;
            }
        }
        true
    })
}
fn create_new(p: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(p)
        .map_err(|e| e.to_string())?;
    f.write_all(bytes)
        .and_then(|_| f.sync_all())
        .map_err(|e| e.to_string())
}
fn allow_env(key: &str) -> bool {
    !matches!(key, "BEVY_ASSET_ROOT" | "CARGO_MANIFEST_DIR" | "RUST_LOG")
        && (!key.starts_with("EISPLANET_") && !key.starts_with("LUNEX_")
            || matches!(key, FLAG | COMMIT | "EISPLANET_TEST_WORLD"))
}
fn prepare() -> Result<Review, String> {
    if std::env::var(FLAG).as_deref() != Ok("1")
        || std::env::args_os().count() != 1
        || std::env::vars_os().any(|(k, _)| !allow_env(&k.to_string_lossy()))
    {
        return Err("E126 unexpected native route flags".into());
    }
    let id = crate::playtest_report::build_id().ok_or("E126 missing build identity")?;
    if id.version().contains("dirty")
        || id.commit() != std::env::var(COMMIT).map_err(|_| "missing pinned native commit")?
    {
        return Err("E126 native build identity mismatch".into());
    }
    let ctx = test_world::active();
    if ctx.mode() != Mode::Sandbox {
        return Err("E126 requires actual E234 marked Sandbox, not Review or personal data".into());
    }
    let root = ctx.root().ok_or("missing isolated root")?.to_path_buf();
    let profile = ctx.data_root().ok_or("missing isolated profile")?;
    let proof = root.join("proof");
    let suffix = root
        .file_name()
        .and_then(|s| s.to_str())
        .and_then(|s| s.strip_prefix("e126-native-"))
        .filter(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        });
    if suffix.is_none()
        || profile != root.join("profile")
        || !plain_dir(&root)
        || !plain_dir(profile)
        || !plain_dir(&proof)
        || !fs::read_dir(&proof)
            .map_err(|e| e.to_string())?
            .next()
            .is_none()
    {
        return Err("E126 fresh exact marked root/profile/proof required".into());
    }
    for key in ["LOCALAPPDATA", "APPDATA", "XDG_DATA_HOME"] {
        if std::env::var_os(key).map(PathBuf::from).as_deref() != Some(profile) {
            return Err("E126 isolated data directory mismatch".into());
        }
    }
    if !absent(&profile.join("Eisplanet/spielstand.eis"))
        || !absent(&profile.join("Eisplanet/spielstand.campaign.eis"))
        || !crate::save::mode_slots(ctx)?.is_empty()
    {
        return Err("E126 refuses existing save slots".into());
    }
    Ok(Review {
        root,
        proof,
        commit: id.commit().into(),
        stage: Stage::Start,
        started: Instant::now(),
        since: Instant::now(),
        epoch: None,
        world: None,
        site: None,
        pending: None,
        result: None,
        accepted: Vec::new(),
        held: false,
        drive_start: None,
        last_tick: None,
        done: false,
    })
}
fn actor(world: &World) -> Option<&crate::session::PlayerState> {
    world
        .get_resource::<Players>()?
        .get(PlayerId::HOST)
        .filter(|p| p.connected)
}
fn receipt(world: &World) -> Option<sandbox::Receipt> {
    world
        .get_resource::<SandboxReplica>()?
        .0
        .as_ref()?
        .receipt(PlayerId::HOST)
}
fn request(world: &mut World, r: Request) -> Result<Option<u32>, String> {
    let prev = receipt(world).map(|p| p.seq);
    let command = sandbox::command(world, r)?;
    sandbox::queue_local(world, command)?;
    Ok(prev)
}
fn authority(world: &World, r: &Review) -> bool {
    let ctx = test_world::for_world(world);
    ctx.mode() == Mode::Sandbox
        && ctx.root() == Some(r.root.as_path())
        && world.get_resource::<Role>() == Some(&Role::Solo)
        && world.get_resource::<LocalPlayer>().map(|p| p.0) == Some(PlayerId::HOST)
        && world.get_resource::<NetStatus>() == Some(&NetStatus::Offline)
        && world.get_resource::<ModeRecord>().is_some_and(|m| {
            Some(m.id()) == r.world && m.mode() == WorldMode::Sandbox && !m.prospectively_eligible()
        })
        && world.get_resource::<SnapshotEpoch>().map(|e| e.0) == r.epoch
        && world
            .get_resource::<SandboxReplica>()
            .and_then(|v| v.0.as_ref())
            .is_some_and(|v| v.weather.is_none() && v.daylight.is_none())
}
fn select_target(world: &World, site: Site) -> Result<HexId, String> {
    let grid = world.resource::<PlanetGrid>();
    let ice = world.resource::<IceWorld>();
    let home = world.resource::<HomeBase>();
    let profile = world.resource::<FrozenCampaignProfile>();
    let cycle = DaylightCycle::from_settings(&profile.settings().tag_nacht, home.anchor)?;
    let desired = match site {
        Site::Equator => -cycle.meridian,
        Site::South => -DVec3::Y,
        Site::North => DVec3::Y,
        Site::Station => return Err("station uses actual spawn".into()),
    };
    let first = grid.hex_at(desired);
    let mut candidates = vec![first];
    candidates.extend(grid.neighbors(first).iter().copied());
    candidates.sort_by(|a, b| {
        grid.center(*b)
            .dot(desired)
            .total_cmp(&grid.center(*a).dot(desired))
            .then(a.cmp(b))
    });
    let contact = VolumeContact::new(grid, Some(ice)).ok_or("actual contact unavailable")?;
    candidates
        .into_iter()
        .find(|&h| {
            let d = grid.center(h);
            let lat = d.y.asin().to_degrees();
            let latitude = match site {
                Site::Equator => lat.abs() < 4.5,
                Site::South => lat < -82.,
                Site::North => lat > 82.,
                _ => false,
            };
            latitude
                && !home.reserves_surface(d, 2.)
                && contact.sample(d).is_some_and(|s| {
                    s.water_radius_m
                        .is_none_or(|wet| wet - s.terrain_radius_m <= 0.04)
                })
        })
        .ok_or_else(|| format!("no real dry supported {site:?} source field"))
}
fn travel(world: &mut World, r: &mut Review, site: Site) -> Result<(), String> {
    let hex = select_target(world, site)?;
    let previous = request(world, Request::Teleport { field: hex })?;
    info!(
        "E126 actual Sandbox Teleport submitted site={site:?} hex={}",
        hex.0
    );
    r.next(Stage::Teleport {
        site,
        hex,
        previous,
    });
    Ok(())
}
fn frame(world: &mut World) -> Option<FrameRecord> {
    let d = *world.get_resource::<CampaignDaylight>()?;
    let camera = world
        .get_resource::<StudioInputs>()?
        .camera
        .filter(|c| c.valid())?;
    let v = world.get_resource::<IceWorld>()?.volume()?;
    let grid = world.get_resource::<PlanetGrid>()?;
    if d.instant.tick != v.simulation_tick {
        return None;
    }
    let hex = grid.hex_at(camera.absolute_position);
    let latitude = camera
        .absolute_position
        .try_normalize()?
        .y
        .asin()
        .to_degrees() as f32;
    if (latitude - d.observer.sky.latitude_deg).abs() > 0.05
        || d.observer.painted.orbit > 0.001
        || world.get::<MainCamera>(camera.entity).is_none()
        || !review_volume_surface_ready(world, hex)
    {
        return None;
    }
    let sky = world.get_resource::<SkyPresentation>()?;
    let paint = *world.get_resource::<PaintedSky>()?;
    if !sky.enabled
        || paint != d.observer.painted
        || (sky.input.latitude_deg - latitude).abs() > 0.05
        || (sky.input.sun_elevation_deg - d.observer.sky.sun_elevation_deg).abs() > 0.02
    {
        return None;
    }
    let camera_ev = world.get::<Exposure>(camera.entity)?.ev100;
    let ambient = world.get_resource::<GlobalAmbientLight>()?.brightness;
    let p = actor(world)?;
    let vehicle = p.vehicle;
    let speed = vehicle.and_then(|id| world.get_resource::<Fleet>()?.all.get(&id).map(|v| v.speed));
    let mut q = world.query_filtered::<(&DirectionalLight, &Transform), With<SunKey>>();
    let (sun, t) = q.single(world).ok()?;
    if (t.rotation * Vec3::Z).distance(d.instant.direction_to_sun.as_vec3()) > 1e-4
        || !camera_ev.is_finite()
        || !ambient.is_finite()
        || ambient <= 0.
        || !sun.illuminance.is_finite()
    {
        return None;
    }
    let solar_lux = sun.illuminance;
    let mut lamps = world.query::<(&crate::models::home_base::daylight::StationLamp, &SpotLight)>();
    let mut station_lamp_ratios = lamps
        .iter(world)
        .filter_map(|(tag, light)| {
            let authored = tag.authored_intensity();
            (authored > 0. && authored.is_finite() && light.intensity.is_finite())
                .then_some(light.intensity / authored)
        })
        .collect::<Vec<_>>();
    station_lamp_ratios.sort_by(f32::total_cmp);
    Some(FrameRecord {
        tick: d.instant.tick,
        global_phase: d.instant.phase,
        local_phase: d.observer.local_phase,
        latitude,
        elevation: d.observer.sky.sun_elevation_deg,
        night: paint.night,
        cloud: paint.cloud_cover,
        orbit: paint.orbit,
        sun: d.instant.direction_to_sun.to_array(),
        camera: camera.absolute_position.to_array(),
        hex: hex.0,
        solar_lux,
        ambient,
        exposure: camera_ev,
        station_factor: d.station_factor,
        vehicle: vehicle.map(|a| a.0),
        speed_m_s: speed,
        station_lamp_ratios,
    })
}
fn actual_station_lamps(f: &FrameRecord) -> bool {
    f.station_lamp_ratios.len() == 7
        && f.station_lamp_ratios
            .iter()
            .all(|v| (*v - f.station_factor).abs() < 0.025)
}
fn capture(world: &mut World, r: &mut Review, shot: Shot, data: FrameRecord) -> Result<(), String> {
    let path = r.proof.join(format!("{}.png", shot.name()));
    if !absent(&path) {
        return Err("E126 native image path exists".into());
    }
    r.pending = Some((shot, data.clone()));
    world.spawn(Screenshot::primary_window()).observe(move|evt:On<ScreenshotCaptured>,mut commands:Commands|{
        // Read actual runtime state at callback, not an invented request image.
        let rgb=evt.image.clone().try_into_dynamic().map(|img|img.to_rgb8());let path=path.clone();let request=data.clone();
        commands.queue(move|world:&mut World|{
            let result=(||->Result<Proof,String>{
                let rgb=rgb.map_err(|_|"native image conversion failed")?;let cb=frame(world).ok_or("native callback no actual E126 frame")?;
                let d=world.get_resource::<CampaignDaylight>().ok_or("callback daylight missing")?;
                if !shot.accepts(d)||cb.tick<request.tick||cb.tick-request.tick>100||cb.hex!=request.hex||cb.vehicle!=request.vehicle{return Err("E126 capture crossed requested real phase/site".into())}
                if shot.site()==Site::Station&&!actual_station_lamps(&cb){return Err("E126 actual seven station lamps do not match authoritative light factor".into())}
                let (w,h)=rgb.dimensions();let mut q=world.query_filtered::<&Window,With<PrimaryWindow>>();let window=q.single(world).map_err(|_|"primary window missing")?;
                if w!=window.physical_width()||h!=window.physical_height()||w<640||h<360{return Err("E126 screenshot/window size mismatch".into())}
                let(mut n,mut bright,mut lo,mut hi)=(0u32,0u32,255u8,0u8);
                for y in (h/8..7*h/8).step_by(4){for x in(w/8..7*w/8).step_by(4){let [r,g,b]=rgb.get_pixel(x,y).0;let v=r.max(g).max(b);n+=1;bright+=u32::from(v>20);lo=lo.min(v);hi=hi.max(v)}}
                if n==0||bright*20<n||hi.saturating_sub(lo)<24{return Err("blank/near-monochrome actual frame".into())}
                if !absent(&path){return Err("E126 image path appeared".into())}rgb.save(&path).map_err(|e|e.to_string())?;
                Ok(Proof{shot:shot.name(),request,callback:cb,width:w,height:h,low:lo,high:hi,nonblack_fraction:bright as f32/n as f32})
            })();
            if let Some(mut review)=world.get_resource_mut::<Review>(){if review.pending.as_ref().is_some_and(|(s,_)|*s==shot){review.result=Some(result)}}
        });
    });
    Ok(())
}
fn wait_receipt(world: &World, previous: Option<u32>, kind: ReceiptKind) -> Result<bool, String> {
    let Some(r) = receipt(world).filter(|r| Some(r.seq) != previous) else {
        return Ok(false);
    };
    if r.kind != Ok(kind) {
        return Err(format!(
            "E126 actual Sandbox receipt rejected/wrong: {:?}",
            r.kind
        ));
    }
    Ok(true)
}
fn advance(world: &mut World, r: &mut Review) -> Result<(), String> {
    if r.started.elapsed().as_secs_f64() > MAX_SECONDS
        || r.since.elapsed().as_secs_f64() > STAGE_SECONDS
    {
        return Err(format!("E126 real route timed out at {:?}", r.stage));
    }
    if r.stage == Stage::Start {
        if *world.resource::<State<GameState>>().get() != GameState::Menu {
            return Ok(());
        }
        if world.get_resource::<ModeRecord>().is_some()
            || world.get_resource::<NetStatus>() != Some(&NetStatus::Offline)
        {
            return Err("E126 not a fresh local title".into());
        }
        let mut draft = FreeplayDraft::standard_with_expedition(WorldSeed(SEED), false)?;
        draft.edit_batch(
            draft.revision(),
            &[
                Edit::number("kampagne.tag_nacht.tageslaenge_s", SECONDS),
                Edit::number("kampagne.tag_nacht.startphase", 0.50),
            ],
        )?;
        let ctx = test_world::for_world(world).clone();
        let plan = LocalRoundPlan::prepare_mode(draft.freeze(), WorldMode::Sandbox, &ctx)?;
        r.world = plan.mode_id();
        plan.install(world, Role::Solo)?;
        r.epoch = world.get_resource::<SnapshotEpoch>().map(|e| e.0);
        r.next(Stage::WaitRound);
        return Ok(());
    }
    if *world.resource::<State<GameState>>().get() != GameState::Playing {
        return Ok(());
    }
    if !authority(world, r) {
        return Err("E126 real session identity/authority/weather changed".into());
    }
    let profile = world.resource::<FrozenCampaignProfile>();
    if profile.settings().tag_nacht.tageslaenge_s.to_bits() != SECONDS.to_bits() {
        return Err("E126 wrong frozen cycle".into());
    }
    if *world.resource::<InputMode>() != InputMode::Play {
        return Ok(());
    }
    let tick = world
        .resource::<IceWorld>()
        .volume()
        .ok_or("no actual volume")?
        .simulation_tick;
    if r.last_tick.is_some_and(|old| tick < old) {
        return Err("E126 real simulation clock rewound".into());
    }
    r.last_tick = Some(tick);
    match r.stage {
        Stage::WaitRound => {
            let Some(f) = frame(world) else { return Ok(()) };
            r.site = Some((Site::Station, HexId(f.hex)));
            r.next(Stage::Capture(Shot::StationDay));
        }
        Stage::Capture(shot) => {
            if let Some(result) = r.result.take() {
                let proof = result?;
                info!(
                    "E126 proof {} request_tick={} callback_tick={} local_phase={:.4} lat={:.3} elevation={:.3}",
                    proof.shot,
                    proof.request.tick,
                    proof.callback.tick,
                    proof.callback.local_phase,
                    proof.callback.latitude,
                    proof.callback.elevation
                );
                r.accepted.push(proof);
                match shot {
                    Shot::StationDay => r.next(Stage::Capture(Shot::StationNight)),
                    Shot::StationNight => travel(world, r, Site::Equator)?,
                    Shot::Dawn => r.next(Stage::Capture(Shot::Noon)),
                    Shot::Noon => r.next(Stage::Capture(Shot::Dusk)),
                    Shot::Dusk => r.next(Stage::Capture(Shot::Midnight)),
                    Shot::Midnight => {
                        let previous = request(
                            world,
                            Request::PlaceVehicle {
                                kind: VehicleKind::GKlasse,
                            },
                        )?;
                        r.next(Stage::SpawnVehicle { previous });
                    }
                    Shot::DriveNight => {
                        let vehicle = actor(world)
                            .and_then(|p| p.vehicle)
                            .ok_or("drive proof lost seat")?;
                        world.resource_mut::<Outbox>().push(ActionKind::ExitVehicle);
                        r.next(Stage::Exit(vehicle));
                    }
                    Shot::SouthA => r.next(Stage::Capture(Shot::SouthB)),
                    Shot::SouthB => travel(world, r, Site::North)?,
                    Shot::NorthA => r.next(Stage::Capture(Shot::NorthB)),
                    Shot::NorthB => r.next(Stage::Finished),
                };
                return Ok(());
            }
            if r.pending.is_some() {
                return Ok(());
            }
            let Some(d) = world.get_resource::<CampaignDaylight>().copied() else {
                return Ok(());
            };
            if !shot.accepts(&d) {
                return Ok(());
            }
            let Some(f) = frame(world) else { return Ok(()) };
            if r.site.is_none_or(|(s, h)| s != shot.site() || h.0 != f.hex) {
                return Err("camera/site changed before capture".into());
            }
            if shot == Shot::DriveNight && f.speed_m_s.is_none_or(|s| s.abs() < 0.5) {
                return Ok(());
            }
            if shot.site() == Site::Station && !actual_station_lamps(&f) {
                return Ok(());
            }
            capture(world, r, shot, f)?;
        }
        Stage::Teleport {
            site,
            hex,
            previous,
        } => {
            if !wait_receipt(world, previous, ReceiptKind::Teleport)? {
                return Ok(());
            }
            let Some(f) = frame(world) else { return Ok(()) };
            if f.hex != hex.0
                || world
                    .resource::<PlanetGrid>()
                    .hex_at(actor(world).ok_or("actor missing")?.pose.pos)
                    != hex
            {
                return Ok(());
            }
            r.site = Some((site, hex));
            r.next(Stage::Capture(match site {
                Site::Equator => Shot::Dawn,
                Site::South => Shot::SouthA,
                Site::North => Shot::NorthA,
                Site::Station => return Err("invalid route".into()),
            }));
        }
        Stage::SpawnVehicle { previous } => {
            if !wait_receipt(world, previous, ReceiptKind::VehicleQueued)? {
                return Ok(());
            }
            let fleet = world.resource::<Fleet>();
            if fleet.all.is_empty() {
                return Ok(());
            }
            if fleet.all.len() != 1 {
                return Err("unexpected vehicle population".into());
            }
            let v = fleet.all.values().next().unwrap();
            if v.kind != VehicleKind::GKlasse || v.driver.is_some() {
                return Err("wrong genuine Sandbox vehicle".into());
            }
            let id = v.id;
            world
                .resource_mut::<Outbox>()
                .push(ActionKind::EnterVehicle(id));
            r.next(Stage::Seat(id));
        }
        Stage::Seat(id) => {
            if actor(world).and_then(|p| p.vehicle) != Some(id)
                || world.get_resource::<CameraMode>() != Some(&CameraMode::Vehicle(id))
            {
                return Ok(());
            }
            let v = world
                .resource::<Fleet>()
                .all
                .get(&id)
                .ok_or("vehicle lost")?;
            if v.driver != Some(Driver::Player(PlayerId::HOST)) {
                return Err("actual seat authority mismatch".into());
            }
            r.drive_start = Some(v.pos);
            r.next(Stage::Drive(id));
        }
        Stage::Drive(id) => {
            let v = world
                .resource::<Fleet>()
                .all
                .get(&id)
                .ok_or("vehicle lost")?;
            let moved = r.drive_start.is_some_and(|p| p.distance(v.pos) > 2.0);
            let Some(d) = world.get_resource::<CampaignDaylight>() else {
                return Ok(());
            };
            if !moved || v.speed.abs() < 0.5 || !Shot::DriveNight.accepts(d) {
                return Ok(());
            }
            let Some(f) = frame(world) else { return Ok(()) };
            if f.vehicle != Some(id.0) {
                return Ok(());
            }
            r.site = Some((Site::Equator, HexId(f.hex)));
            r.next(Stage::Capture(Shot::DriveNight));
        }
        Stage::Exit(id) => {
            if actor(world).and_then(|p| p.vehicle) == Some(id) {
                return Ok(());
            }
            if world.get_resource::<CameraMode>() != Some(&CameraMode::Walk) {
                return Ok(());
            }
            travel(world, r, Site::South)?;
        }
        Stage::Finished => {
            if r.accepted.len() != 11 {
                return Err("E126 incomplete native sequence".into());
            }
            #[derive(Serialize)]
            struct NativeReceipt<'a> {
                commit: &'a str,
                seed: u64,
                frozen_day_seconds: f64,
                actual_dynamic_profile: &'static str,
                physical_rejoin: &'static str,
                forest_transition: &'static str,
                images: &'a [Proof],
            }
            let receipt = NativeReceipt {
                commit: &r.commit, seed: SEED, frozen_day_seconds: SECONDS,
                actual_dynamic_profile: "E234 Sandbox; E157 frozen short cycle; real fixed simulation; stable default weather",
                physical_rejoin: "not tested by this local run",
                forest_transition: "not tested unless visually confirmed in actual route",
                images: &r.accepted,
            };
            let encoded = toml::to_string_pretty(&receipt).map_err(|e| e.to_string())?;
            create_new(&r.proof.join("receipt.toml"), encoded.as_bytes())?;
            r.done = true;
            world.write_message(AppExit::Success);
        }
        Stage::Start => unreachable!(),
    }
    Ok(())
}
fn update(world: &mut World) {
    let Some(mut r) = world.remove_resource::<Review>() else {
        return;
    };
    if !r.done {
        if let Err(err) = advance(world, &mut r) {
            r.done = true;
            error!("E126 NATIVE REJECTED {:?}: {err}", r.stage);
            let _ = create_new(&r.proof.join("failure.txt"), err.as_bytes());
            world.write_message(AppExit::error());
        }
    }
    world.insert_resource(r);
}
// Actual in-process native keyboard input, no OS-global keyboard/focus. Only
// hold W in the confirmed real seat at night; do not corrupt the ordinary
// camera/physics or allow a long drive while waiting for the phase.
fn drive_key(
    mut r: ResMut<Review>,
    windows: Query<(Entity, &Window), With<PrimaryWindow>>,
    day: Option<Res<CampaignDaylight>>,
    mut keys: MessageWriter<KeyboardInput>,
) {
    let Ok((window, w)) = windows.single() else {
        return;
    };
    let driving = matches!(r.stage, Stage::Drive(_) | Stage::Capture(Shot::DriveNight));
    let wanted = !r.done
        && driving
        && w.focused
        && day
            .as_ref()
            .is_some_and(|d| d.observer.painted.night > 0.97);
    if wanted != r.held {
        keys.write(KeyboardInput {
            key_code: KeyCode::KeyW,
            logical_key: Key::Character("w".into()),
            state: if wanted {
                ButtonState::Pressed
            } else {
                ButtonState::Released
            },
            text: None,
            repeat: false,
            window,
        });
        r.held = wanted;
    }
}

pub(crate) struct DaylightNativeReviewPlugin;
impl Plugin for DaylightNativeReviewPlugin {
    fn build(&self, app: &mut App) {
        if std::env::var_os(FLAG).is_none() {
            return;
        }
        match prepare() {
            Ok(r) => {
                app.insert_resource(r)
                    .add_systems(PreUpdate, drive_key.before(InputSystems))
                    .add_systems(Update, update.after(StudioSet::ApplyInputs));
            }
            Err(err) => {
                eprintln!("E126 native route rejected before start: {err}");
                app.add_systems(Startup, |mut exit: MessageWriter<AppExit>| {
                    exit.write(AppExit::error());
                });
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::balancing::campaign::DayNightSettings;
    fn sample(c: DaylightCycle, fraction: f64, radial: DVec3) -> CampaignDaylight {
        let instant = c.instant((fraction * c.period_ticks() as f64).round() as u64);
        CampaignDaylight {
            instant,
            observer: instant.observer(radial, 1., 0.2, 0., 0.).unwrap(),
            station_factor: instant.station_light_factor(DVec3::Z).unwrap(),
        }
    }
    #[test]
    fn e126_native_route_real_cycle_conditions_have_distinct_equator_and_polar_phases() {
        let settings = DayNightSettings {
            tageslaenge_s: SECONDS,
            achsenneigung_grad: 23.,
            startphase: 0.,
        };
        let c = DaylightCycle::from_settings(&settings, DVec3::Z).unwrap();
        for (shot, fraction, radial) in [
            (Shot::Dawn, 0.25, DVec3::Z),
            (Shot::Noon, 0.5, DVec3::Z),
            (Shot::Dusk, 0.75, DVec3::Z),
            (Shot::Midnight, 0., DVec3::Z),
            (Shot::SouthA, 0.16, -DVec3::Y),
            (Shot::SouthB, 0.63, -DVec3::Y),
            (Shot::NorthA, 0.16, DVec3::Y),
            (Shot::NorthB, 0.63, DVec3::Y),
        ] {
            let witness = sample(c, fraction, radial);
            assert!(shot.accepts(&witness), "unreachable native phase {shot:?}");
            if radial.y.abs() > 0.9 {
                assert!(!shot.accepts(&sample(c, fraction, -radial)));
            }
        }
        assert!(!Shot::Dawn.accepts(&sample(c, 0.75, DVec3::Z)));
        assert!(!Shot::DriveNight.accepts(&sample(c, 0.5, DVec3::Z)));
        assert!(allow_env(FLAG) && allow_env(COMMIT) && allow_env("EISPLANET_TEST_WORLD"));
        assert!(
            !allow_env("EISPLANET_REVIEW_CASE")
                && !allow_env("EISPLANET_E226_ART")
                && !allow_env("BEVY_ASSET_ROOT")
        );
    }
}
