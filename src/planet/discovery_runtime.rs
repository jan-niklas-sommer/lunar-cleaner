//! E199/E200 authoritative world lifecycle. Fresh configured volume sessions
//! freeze placement only after actual volume and gas field generation;
//! restore/join consume a validated host DTO instead of local config or RNG.
//! The existing E97/E101 receipt is the sole source of discovery log entries.
use super::{
    discoveries::{
        DiscoveryConfig, DiscoveryEntry, DiscoveryFamily, DiscoveryJournal, DiscoveryLayout,
        DiscoverySnapshot, ReservedDisk,
    },
    grid::PlanetGrid,
    ice::IceWorld,
    volume_round::VolumeRound,
};
use crate::{
    balancing::Balancing,
    game::home_base::HomeBase,
    models::discoveries::{self as art, DiscoveryModelsPlugin},
    session::{GameState, Role, RoundSetup, SimSet, TickVolume},
    supply::gas::GasNetwork,
};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};

pub const DTO_VERSION: u16 = 1;

/// Versioned optional world metadata. No changes to historical legacy/volume
/// archives; the central versioned adapter carries this only when activated.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DiscoveryStateDto {
    pub version: u16,
    pub config: DiscoveryConfig,
    pub reserved: Vec<ReservedDisk>,
    pub journal: DiscoverySnapshot,
}

/// A validated detached install. Fields intentionally private so a caller
/// cannot pair an arbitrary journal or layout with newly installed volume.
pub struct PreparedDiscovery {
    config: DiscoveryConfig,
    reserved: Vec<ReservedDisk>,
    layout: DiscoveryLayout,
    journal: DiscoveryJournal,
}
#[derive(Resource, Clone, Debug)]
pub struct DiscoveryRuntime {
    config: DiscoveryConfig,
    reserved: Vec<ReservedDisk>,
    fault: Option<String>,
}
impl DiscoveryRuntime {
    pub fn fault(&self) -> Option<&str> {
        self.fault.as_deref()
    }
    pub fn active(&self) -> bool {
        self.fault.is_none()
    }
}
/// Host-only transient notifications. Rejoin/install writes no event. UI
/// displays the ordinary stable journal for retained history; this vector
/// carries exactly the newly committed entries of the current FixedUpdate.
#[derive(Resource, Default, Clone, Debug)]
pub struct NewDiscoveries(pub Vec<DiscoveryEntry>);

/// Reservations derive from the actual frozen initial gas positions, not
/// camera, current reveal flag, current player location or current thaw.
fn gas_reservations(
    grid: &PlanetGrid,
    round: &VolumeRound,
    gas: &GasNetwork,
    values: &Balancing,
) -> Result<Vec<ReservedDisk>, String> {
    let spec = round
        .profile
        .strata
        .fahrwerk
        .fundamente
        .get("gasanschluss")
        .ok_or("E199 frozen gas foundation missing")?;
    let extent = spec.half_extent().max(values.versorgung.bauabstand_m);
    if !extent.is_finite() || extent <= 0. {
        return Err("E199 invalid actual gas clearance".into());
    }
    let mut disks = Vec::with_capacity(gas.fields.len());
    for field in &gas.fields {
        let d = field
            .pos
            .try_normalize()
            .filter(|_| field.pos.is_finite())
            .ok_or("E199 invalid actual gas field position")?;
        let bed = round
            .relief
            .ground_radius(d)
            .ok_or("E199 gas field bed missing")?;
        if !bed.is_finite() || bed <= 0. {
            return Err("E199 invalid actual gas field bed".into());
        }
        disks.push(ReservedDisk {
            direction: d,
            radius_ref_m: extent * grid.radius() / bed,
        });
    }
    disks.sort_by(|a, b| {
        a.direction
            .x
            .total_cmp(&b.direction.x)
            .then(a.direction.y.total_cmp(&b.direction.y))
            .then(a.direction.z.total_cmp(&b.direction.z))
            .then(a.radius_ref_m.total_cmp(&b.radius_ref_m))
    });
    Ok(disks)
}
// A revealed gas marker moves radially to the actual ground. Re-normalizing
// that scaled f64 position can change a last bit, but must not move any
// frozen discovery. Compare its physical direction to the original stored
// reservation, then retain the original canonical bytes for layout identity.
fn same_reservations(a: &[ReservedDisk], b: &[ReservedDisk]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.direction.distance(b.direction) <= 1e-10
                && (a.radius_ref_m - b.radius_ref_m).abs() <= 1e-7
        })
}
fn normalize_new_config(mut c: DiscoveryConfig, r: f64) -> Result<DiscoveryConfig, String> {
    for spec in &mut c.family {
        // E200 measured real model envelopes override only the Fresh layout;
        // never apply this to a loaded/replicated frozen profile.
        art::asset_spec(spec.family).set_new_world_geometry(spec)?;
    }
    c.family.sort_by_key(|s| s.family);
    c.validate(r)?;
    if c.family.iter().any(|f| f.count == 0) {
        return Err("E199 configured discovery round requires all seven families".into());
    }
    Ok(c)
}
fn verify_frozen_config(c: &DiscoveryConfig, r: f64) -> Result<(), String> {
    c.validate(r)?;
    if c.family.iter().zip(DiscoveryFamily::ALL).any(|(s, f)| {
        let a = art::asset_spec(f);
        s.family != f
            || s.count == 0
            || s.footprint_radius_m < a.footprint_radius_m
            || s.model_height_m < a.model_height_m
    }) {
        return Err("E199 frozen seven-family schema/envelope mismatch".into());
    }
    Ok(())
}
/// Detached staging for a genuinely fresh authoritative E97 world. Caller
/// supplies explicitly validated tuning, no implicit runtime rarity defaults.
pub fn prepare_new(
    config: DiscoveryConfig,
    round: &VolumeRound,
    grid: &PlanetGrid,
    home: &HomeBase,
    gas: &GasNetwork,
    values: &Balancing,
) -> Result<PreparedDiscovery, String> {
    if round.accounting.last_seq().is_some() || round.removed_m3() != 0. {
        return Err("E199 cannot silently start discoveries in an already thawed save".into());
    }
    let config = normalize_new_config(config, grid.radius())?;
    let reserved = gas_reservations(grid, round, gas, values)?;
    let layout = DiscoveryLayout::generate(round, grid, home, config.clone(), &reserved)?;
    let journal = DiscoveryJournal::new(&layout);
    Ok(PreparedDiscovery {
        config,
        reserved,
        layout,
        journal,
    })
}
fn restore_journal(
    layout: &DiscoveryLayout,
    round: &VolumeRound,
    grid: &PlanetGrid,
    snapshot: DiscoverySnapshot,
) -> Result<DiscoveryJournal, String> {
    // Active worlds observe every actual confirmed receipt. A truncated
    // snapshot can't silently suppress an already fully exposed discovery.
    if snapshot.last_seen_seq != round.accounting.last_seq() {
        return Err("E199 journal not captured at matching committed volume receipt".into());
    }
    let journal = DiscoveryJournal::restore(layout, round, grid, snapshot)?;
    for s in layout.sites() {
        if s.fully_clear(round, grid)? != journal.entry(s.id).is_some() {
            return Err("E199 journal omitted (or invented) a fully revealed discovery".into());
        }
    }
    Ok(journal)
}
/// Pure pre-publish hook for save/host-rejoin staging. Uses only loaded
/// volume, its actual world generation, and the host's versioned DTO. No
/// reloading local rarity or rewriting buried positions.
pub fn restore_before_publish(
    dto: &DiscoveryStateDto,
    round: &VolumeRound,
    grid: &PlanetGrid,
    home: &HomeBase,
    gas: &GasNetwork,
    values: &Balancing,
) -> Result<PreparedDiscovery, String> {
    if dto.version != DTO_VERSION {
        return Err("E199 unsupported discovery DTO version".into());
    }
    verify_frozen_config(&dto.config, grid.radius())?;
    let current = gas_reservations(grid, round, gas, values)?;
    if !same_reservations(&dto.reserved, &current) {
        return Err("E199 frozen gas-field exclusions changed".into());
    }
    let reserved = dto.reserved.clone();
    let layout = DiscoveryLayout::generate(round, grid, home, dto.config.clone(), &reserved)?;
    let journal = restore_journal(&layout, round, grid, dto.journal.clone())?;
    Ok(PreparedDiscovery {
        config: dto.config.clone(),
        reserved,
        layout,
        journal,
    })
}

/// Called only after central fresh session creation, or after detached
/// volume/snapshot validation and actual installation. It is not a guess
/// based on a GUI event; RoundSetup itself precedes actual volume installation.
pub fn install_prepared(world: &mut World, prepared: PreparedDiscovery) -> Result<(), String> {
    {
        let grid = world
            .get_resource::<PlanetGrid>()
            .ok_or("E199 grid missing at install")?;
        let round = world
            .get_resource::<IceWorld>()
            .and_then(IceWorld::volume)
            .ok_or("E199 volume missing at install")?;
        let home = world
            .get_resource::<HomeBase>()
            .ok_or("E199 base missing")?;
        let gas = world
            .get_resource::<GasNetwork>()
            .ok_or("E199 gas missing")?;
        let values = world
            .get_resource::<Balancing>()
            .ok_or("E199 balancing missing")?;
        if !prepared.layout.same_world(round, grid)
            || prepared.journal.last_seen_seq() != round.accounting.last_seq()
            || !same_reservations(
                &prepared.reserved,
                &gas_reservations(grid, round, gas, values)?,
            )
        {
            return Err("E199 prepared discovery does not match installed world".into());
        }
        // Check the base-dependent namespace again before publish; no old
        // prepared result is allowed on a different HomeBase anchor.
        if !prepared.layout.matches_frozen_inputs(
            round,
            &prepared.config,
            home,
            &prepared.reserved,
        )? {
            return Err("E199 prepared discovery base/world mismatch".into());
        }
    }
    world.insert_resource(DiscoveryRuntime {
        config: prepared.config,
        reserved: prepared.reserved,
        fault: None,
    });
    world.insert_resource(prepared.layout);
    world.insert_resource(prepared.journal);
    world.insert_resource(NewDiscoveries::default());
    Ok(())
}
/// Central fresh host/Solo path after actual gas field preparation.
pub fn install_new(world: &mut World, config: DiscoveryConfig) -> Result<(), String> {
    if !world
        .get_resource::<Role>()
        .is_some_and(|r| *r != Role::Guest)
    {
        return Err("E199 guests cannot create a new discovery layout".into());
    }
    let prepared = prepare_new(
        config,
        world
            .get_resource::<IceWorld>()
            .and_then(IceWorld::volume)
            .ok_or("E199 actual volume missing")?,
        world
            .get_resource::<PlanetGrid>()
            .ok_or("E199 grid missing")?,
        world
            .get_resource::<HomeBase>()
            .ok_or("E199 base missing")?,
        world
            .get_resource::<GasNetwork>()
            .ok_or("E199 gas generation missing")?,
        world
            .get_resource::<Balancing>()
            .ok_or("E199 balancing missing")?,
    )?;
    install_prepared(world, prepared)
}
/// Capture one matching host state in the same fixed-tick publish/save
/// transaction that captures the volume; no silent old metadata on fault.
pub fn capture(world: &World) -> Result<Option<DiscoveryStateDto>, String> {
    let (state, layout, journal) = (
        world.get_resource::<DiscoveryRuntime>(),
        world.get_resource::<DiscoveryLayout>(),
        world.get_resource::<DiscoveryJournal>(),
    );
    let (Some(state), Some(layout), Some(journal)) = (state, layout, journal) else {
        if state.is_none() && layout.is_none() && journal.is_none() {
            return Ok(None);
        }
        return Err("E199 incomplete active discovery resources".into());
    };
    if let Some(fault) = state.fault() {
        return Err(format!("E199 discovery halted: {fault}"));
    }
    let round = world
        .get_resource::<IceWorld>()
        .and_then(IceWorld::volume)
        .ok_or("E199 missing active volume")?;
    let grid = world
        .get_resource::<PlanetGrid>()
        .ok_or("E199 missing active grid")?;
    if !layout.same_world(round, grid) || journal.last_seen_seq() != round.accounting.last_seq() {
        return Err("E199 discovery/volume publication sequence mismatch".into());
    }
    Ok(Some(DiscoveryStateDto {
        version: DTO_VERSION,
        config: state.config.clone(),
        reserved: state.reserved.clone(),
        journal: journal.snapshot(),
    }))
}
/// Validates a host delta against detached staged actual volume, returning
/// the journal without touching the live guest world. This is cheaper than
/// regenerating a layout on every E97 receipt.
pub fn prepare_guest_delta(
    world: &World,
    round: &VolumeRound,
    grid: &PlanetGrid,
    dto: &DiscoveryStateDto,
) -> Result<DiscoveryJournal, String> {
    if world
        .get_resource::<Role>()
        .is_none_or(|r| *r != Role::Guest)
    {
        return Err("E199 only guest accepts host discovery delta".into());
    }
    let state = world
        .get_resource::<DiscoveryRuntime>()
        .ok_or("E199 guest has no validated initial discovery snapshot")?;
    let layout = world
        .get_resource::<DiscoveryLayout>()
        .ok_or("E199 guest layout missing")?;
    let prior = world
        .get_resource::<DiscoveryJournal>()
        .ok_or("E199 guest journal missing")?;
    if !state.active()
        || dto.version != DTO_VERSION
        || dto.config != state.config
        || dto.reserved != state.reserved
    {
        return Err("E199 running guest configuration cannot be relaid out".into());
    }
    let next = restore_journal(layout, round, grid, dto.journal.clone())?;
    if next.last_seen_seq() < prior.last_seen_seq()
        || prior.entries().any(|e| next.entry(e.id) != Some(e))
    {
        return Err("E199 host delta removed or rewrote an existing discovery".into());
    }
    Ok(next)
}
/// Central transaction calls after the matching validated staged volume is
/// committed. No replay of historical announcements.
pub fn install_guest_delta(world: &mut World, journal: DiscoveryJournal) -> Result<(), String> {
    let layout = world
        .get_resource::<DiscoveryLayout>()
        .ok_or("E199 no guest layout")?;
    let round = world
        .get_resource::<IceWorld>()
        .and_then(IceWorld::volume)
        .ok_or("E199 no guest volume")?;
    let grid = world
        .get_resource::<PlanetGrid>()
        .ok_or("E199 no guest grid")?;
    if world
        .get_resource::<Role>()
        .is_none_or(|r| *r != Role::Guest)
        || !layout.same_world(round, grid)
        || journal.snapshot().world != layout.world
        || journal.last_seen_seq() != round.accounting.last_seq()
    {
        return Err("E199 stale guest discovery publication".into());
    }
    world.insert_resource(journal);
    world.insert_resource(NewDiscoveries::default());
    Ok(())
}

/// Clears ONLY the world-specific discovery state. Assets remain shared and
/// are invalidated separately when their actual imported WorldAsset changes.
fn reset_round(world: &mut World) {
    world.remove_resource::<DiscoveryRuntime>();
    world.remove_resource::<DiscoveryLayout>();
    world.remove_resource::<DiscoveryJournal>();
    world.insert_resource(NewDiscoveries::default());
}
fn observe_tick(
    role: Res<Role>,
    grid: Res<PlanetGrid>,
    ice: Res<IceWorld>,
    tick: Res<TickVolume>,
    state: Option<ResMut<DiscoveryRuntime>>,
    layout: Option<Res<DiscoveryLayout>>,
    journal: Option<ResMut<DiscoveryJournal>>,
    mut new: ResMut<NewDiscoveries>,
) {
    if !new.0.is_empty() {
        new.0.clear();
    }
    if *role == Role::Guest {
        return;
    }
    let (Some(mut state), Some(layout), Some(mut journal)) = (state, layout, journal) else {
        return;
    };
    if !state.active() {
        return;
    }
    let result = (|| -> Result<Vec<DiscoveryEntry>, String> {
        let round = ice.volume().ok_or("E199 active world lost actual volume")?;
        if !layout.same_world(round, &grid) {
            return Err("E199 active volume changed without frozen layout".into());
        }
        match tick.receipt.as_ref() {
            Some(r) => {
                journal.observe_confirmed_deltas(*role, &layout, round, &grid, &tick.deltas, r)
            }
            None if journal.last_seen_seq() == round.accounting.last_seq() => Ok(Vec::new()),
            None => {
                Err("E199 missed committed volume receipt; halt rather than invent a log".into())
            }
        }
    })();
    match result {
        Ok(entries) => {
            for e in &entries {
                info!(
                    "DISCOVERY_CONFIRMED family={} id={:?} receipt={} causes={:?}",
                    e.id.family.key(),
                    e.id,
                    e.confirmed_seq,
                    e.batch_causes
                );
            }
            if !entries.is_empty() {
                new.0 = entries;
            }
        }
        Err(e) => {
            error!("E199 fail closed: {e}");
            state.fault = Some(e);
        }
    }
}
pub struct DiscoveryRuntimePlugin;
impl Plugin for DiscoveryRuntimePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NewDiscoveries>()
            .add_systems(RoundSetup, reset_round)
            .add_systems(
                FixedUpdate,
                observe_tick
                    .in_set(SimSet::AfterThaw)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_plugins(DiscoveryModelsPlugin);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::{ToolFamily, WorldSeed},
        economy::ledger::Ledger,
        planet::{discoveries::FamilySpec, excavation::VolumeHit},
        save::format_v4::VolumeSave,
        session::types::*,
        supply::gas::GasField,
        tools::thermal::ThermalHit,
    };
    use bevy::math::DVec3;
    // Explicit isolated candidate tuning for regression only. Production is
    // provided by the verified new-world balancing adapter.
    fn tuning() -> DiscoveryConfig {
        DiscoveryConfig {
            min_gap_m: 4.,
            attempts_per_family: 1800,
            family: DiscoveryFamily::ALL
                .into_iter()
                .map(|family| FamilySpec {
                    family,
                    count: 1,
                    footprint_radius_m: 0.1,
                    model_height_m: 0.1,
                    burial_cover_m: 0.9,
                    outline_cover_m: 0.6,
                    biomes: [true; 6],
                    min_biome_weight: 0.15,
                    max_slope_deg: 24.,
                    bed_tolerance_m: 0.4,
                    dry_bed: true,
                    scanner_min_level: 2,
                })
                .collect(),
        }
    }
    fn fixture() -> (Balancing, PlanetGrid, HomeBase, VolumeRound, GasNetwork) {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let round = VolumeRound::new(profile, &grid, &home).unwrap();
        let mut gas = GasNetwork::default();
        gas.fields.push(GasField {
            id: GasFieldId(0),
            hex: grid.hex_at(home.anchor),
            pos: home.anchor * grid.radius(),
            revealed: true,
        });
        (values, grid, home, round, gas)
    }
    fn app_with_world(
        values: Balancing,
        grid: PlanetGrid,
        home: HomeBase,
        round: VolumeRound,
        gas: GasNetwork,
        role: Role,
    ) -> App {
        let mut app = App::new();
        app.init_schedule(RoundSetup)
            .init_schedule(FixedUpdate)
            .insert_resource(State::new(GameState::Playing))
            .add_plugins(DiscoveryRuntimePlugin);
        let mut ice = IceWorld::new(&grid, values.welt.abschluss_prozent);
        ice.install_volume(round);
        app.insert_resource(values)
            .insert_resource(grid)
            .insert_resource(home)
            .insert_resource(ice)
            .insert_resource(gas)
            .insert_resource(role)
            .init_resource::<TickVolume>()
            .init_resource::<Ledger>();
        app.world_mut().run_schedule(RoundSetup);
        app
    }
    #[test]
    fn e199_e200_live_actual_fixed_receipt_and_silent_validated_guest_rejoin() {
        let (values, grid, home, round, gas) = fixture();
        let mut host = app_with_world(
            values.clone(),
            grid,
            home.clone(),
            round,
            gas.clone(),
            Role::Host,
        );
        install_new(host.world_mut(), tuning()).unwrap();
        let initial = capture(host.world()).unwrap().unwrap();
        let s = host
            .world()
            .resource::<DiscoveryLayout>()
            .sites()
            .find(|s| s.id.family == DiscoveryFamily::Fossil)
            .unwrap()
            .clone();
        assert_eq!(
            s.footprint_radius_m,
            art::asset_spec(DiscoveryFamily::Fossil).footprint_radius_m
        );
        assert!(
            host.world()
                .resource::<DiscoveryLayout>()
                .sites()
                .all(|s| s.footprint_radius_m == art::asset_spec(s.id.family).footprint_radius_m)
        );
        let profile = host
            .world()
            .resource::<IceWorld>()
            .volume()
            .unwrap()
            .profile
            .clone();
        let g = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let initial_guest = VolumeRound::new(profile.clone(), &g, &home).unwrap();
        let prepared =
            restore_before_publish(&initial, &initial_guest, &g, &home, &gas, &values).unwrap();
        let mut guest = app_with_world(
            values.clone(),
            g,
            home.clone(),
            initial_guest,
            gas.clone(),
            Role::Guest,
        );
        assert!(install_new(guest.world_mut(), tuning()).is_err());
        install_prepared(guest.world_mut(), prepared).unwrap();
        let hit = {
            let thermal = ThermalHit {
                family: ToolFamily::Plasma,
                energy_uj: 8_000_000_000,
            };
            VolumeHit {
                thermal,
                surface: SurfaceHit {
                    cause: Cause::Player(PlayerId::HOST),
                    shape: HitShape::Disc {
                        center: s.direction,
                        radius_m: s.footprint_ref_m + 0.2,
                    },
                    max_area_m2: None,
                    thermal: Some(thermal),
                },
            }
        };
        let (report, receipt) = host
            .world_mut()
            .resource_scope(|w, mut ice: Mut<IceWorld>| {
                w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                    ice.volume_mut().unwrap().process(
                        w.resource::<PlanetGrid>(),
                        w.resource::<Balancing>(),
                        &mut ledger,
                        &[hit],
                    )
                })
            })
            .unwrap();
        let receipt = receipt.expect("actual existing volume transaction");
        host.world_mut().insert_resource(TickVolume {
            deltas: report.deltas,
            contacts: report.contacts,
            receipt: Some(receipt.clone()),
        });
        assert!(
            capture(host.world()).is_err(),
            "no stale publication before actual AfterThaw observation"
        );
        host.world_mut().run_schedule(FixedUpdate);
        let observed = host.world().resource::<NewDiscoveries>();
        assert_eq!(observed.0.len(), 1);
        assert_eq!(observed.0[0].id, s.id);
        assert_eq!(observed.0[0].confirmed_seq, receipt.seq);
        assert!(
            host.world()
                .resource::<DiscoveryJournal>()
                .entry(s.id)
                .is_some()
        );
        // Replay same actual receipt in the same fixed pipeline: no duplicate.
        host.world_mut().run_schedule(FixedUpdate);
        assert!(host.world().resource::<NewDiscoveries>().0.is_empty());
        let next = capture(host.world()).unwrap().unwrap();
        let bytes = postcard::to_stdvec(&next).unwrap();
        let serialized: DiscoveryStateDto = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(serialized, next);
        let live = host.world().resource::<IceWorld>().volume().unwrap();
        let saved = VolumeSave::from_excavation(
            &live.profile,
            &live.excavation,
            &live.accounting,
            live.simulation_tick,
        )
        .unwrap();
        let g = guest.world().resource::<PlanetGrid>();
        let mut staged = VolumeRound::new(profile, &g, &home).unwrap();
        staged.excavation = saved.stage_generated_excavation(&g, &staged).unwrap();
        staged.accounting = saved.accounting.clone();
        staged.simulation_tick = saved.simulation_tick;
        let prepared_delta = prepare_guest_delta(guest.world(), &staged, &g, &serialized).unwrap();
        let mut truncated = serialized.clone();
        truncated.journal.entries.clear();
        assert!(prepare_guest_delta(guest.world(), &staged, &g, &truncated).is_err());
        // A gas marker only changes radius after uncovering; preserve the
        // original frozen directions/IDs instead of re-normalizing identity.
        let mut radial = gas.clone();
        radial.fields[0].pos *= 0.997;
        let restored =
            restore_before_publish(&serialized, &staged, &g, &home, &radial, &values).unwrap();
        assert_eq!(restored.layout.world, serialized.journal.world);
        assert_eq!(restored.journal.snapshot(), serialized.journal);
        guest
            .world_mut()
            .resource_mut::<IceWorld>()
            .install_volume(staged);
        install_guest_delta(guest.world_mut(), prepared_delta).unwrap();
        assert_eq!(capture(guest.world()).unwrap(), Some(serialized));
        guest.world_mut().run_schedule(FixedUpdate);
        assert!(guest.world().resource::<NewDiscoveries>().0.is_empty());
        host.world_mut().run_schedule(RoundSetup);
        assert_eq!(capture(host.world()).unwrap(), None);
    }
    #[test]
    fn e199_e200_live_missed_real_receipt_halts_instead_of_inventing_log() {
        let (values, grid, home, round, gas) = fixture();
        let mut host = app_with_world(values, grid, home, round, gas, Role::Host);
        install_new(host.world_mut(), tuning()).unwrap();
        let s = host
            .world()
            .resource::<DiscoveryLayout>()
            .sites()
            .next()
            .unwrap()
            .clone();
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 8_000_000_000,
        };
        let hit = VolumeHit {
            thermal,
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc {
                    center: s.direction,
                    radius_m: s.footprint_ref_m + 0.2,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            },
        };
        let (_, real) = host
            .world_mut()
            .resource_scope(|w, mut ice: Mut<IceWorld>| {
                w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                    ice.volume_mut().unwrap().process(
                        w.resource::<PlanetGrid>(),
                        w.resource::<Balancing>(),
                        &mut ledger,
                        &[hit],
                    )
                })
            })
            .unwrap();
        assert!(real.is_some());
        // Intentionally drop the actual receipt in this negative test only.
        host.world_mut().run_schedule(FixedUpdate);
        assert!(
            host.world()
                .resource::<DiscoveryRuntime>()
                .fault()
                .is_some()
        );
        assert_eq!(
            host.world()
                .resource::<DiscoveryJournal>()
                .entries()
                .count(),
            0
        );
        assert!(capture(host.world()).is_err());
    }
}
