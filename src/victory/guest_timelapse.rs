//! E125 guest: one bounded authenticated host playback witness at victory.
//! The existing atomic replication path transports absolute bytes; playback
//! remains a local immutable view, not a second simulation, save or history.
use super::{
    Victory,
    timelapse::{HistoryArchive, HistoryRuntime},
};
use crate::{
    game::home_base::HomeBase,
    net::sync::NetStatus,
    planet::{grid::PlanetGrid, ice::IceWorld, volume_round::VolumeRound},
    save::depth::checksum,
    session::{
        FrozenCampaignProfile, GameState, LocalPlayer, ReplicateAppExt, Role, SimSet,
        SnapshotEpoch, types::PlayerId,
    },
};
use bevy::prelude::*;
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, Visitor},
};
use std::fmt;

// Safely below the existing 8MiB delta metadata and 256MiB snapshot envelope.
// The archive itself remains exact at retained frames; no local extrapolation.
// Its default, empty state adds only the enum discriminator to ordinary play.
pub(crate) const MAX_GUEST_ARCHIVE_BYTES: usize = 2 << 20;
const SHARE_VERSION: u8 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
struct BoundedArchive(Vec<u8>);
impl Serialize for BoundedArchive {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.len() > MAX_GUEST_ARCHIVE_BYTES {
            return Err(serde::ser::Error::custom("E125 guest archive too large"));
        }
        serializer.serialize_bytes(&self.0)
    }
}
impl<'de> Deserialize<'de> for BoundedArchive {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Bounded;
        impl<'de> Visitor<'de> for Bounded {
            type Value = BoundedArchive;
            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("at most 2 MiB of E125 archive bytes")
            }
            fn visit_bytes<E: de::Error>(self, bytes: &[u8]) -> Result<Self::Value, E> {
                if bytes.len() > MAX_GUEST_ARCHIVE_BYTES {
                    return Err(E::custom("E125 guest archive exceeds bounded input"));
                }
                // Postcard's deserialize_bytes borrows the already bounded
                // message payload; length checked before this one allocation.
                Ok(BoundedArchive(bytes.to_vec()))
            }
            fn visit_borrowed_bytes<E: de::Error>(
                self,
                bytes: &'de [u8],
            ) -> Result<Self::Value, E> {
                self.visit_bytes(bytes)
            }
        }
        deserializer.deserialize_bytes(Bounded)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Stamp {
    version: u8,
    seed: u64,
    radius_bits: u64,
    fields: u32,
    world_digest: u64,
    home_digest: u64,
    campaign_digest: Option<u64>,
    final_tick: u64,
    receipt: Option<u64>,
}
impl Stamp {
    fn for_world(
        grid: &PlanetGrid,
        volume: &VolumeRound,
        home: &HomeBase,
        campaign: Option<&FrozenCampaignProfile>,
        final_tick: u64,
    ) -> Result<Self, String> {
        if final_tick > volume.simulation_tick
            || grid.radius() != volume.profile.radius_m
            || grid.len() == 0
            || grid.len() > 100_000
            || home.radius_m != grid.radius()
            || home.anchor.distance(volume.relief.start_direction()) > 1e-8
        {
            return Err("E125 guest archive invalid world identity".into());
        }
        let world_digest =
            checksum(&postcard::to_stdvec(&volume.profile).map_err(|e| e.to_string())?);
        let home_digest = checksum(&postcard::to_stdvec(home).map_err(|e| e.to_string())?);
        let campaign_digest = campaign
            .map(|c| c.encode().map(|b| checksum(&b)))
            .transpose()?;
        Ok(Self {
            version: SHARE_VERSION,
            seed: volume.profile.seed.0,
            radius_bits: grid.radius().to_bits(),
            fields: grid.len() as u32,
            world_digest,
            home_digest,
            campaign_digest,
            final_tick,
            receipt: volume.accounting.last_seq(),
        })
    }
    fn matches(
        self,
        grid: &PlanetGrid,
        volume: &VolumeRound,
        home: &HomeBase,
        campaign: Option<&FrozenCampaignProfile>,
    ) -> bool {
        Self::for_world(grid, volume, home, campaign, self.final_tick)
            .is_ok_and(|stamp| stamp == self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum ShareFailure {
    TooLarge,
    NoConfirmedHistory,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Publication {
    Pending,
    Unavailable {
        stamp: Stamp,
        reason: ShareFailure,
    },
    Ready {
        stamp: Stamp,
        bytes: BoundedArchive,
        digest: u64,
    },
}

/// Transient exact state through the existing authenticated host snapshot/
/// delta registry. In particular NOT in CP02, disk V4 or official progress.
#[derive(Resource, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GuestHistoryWire(Publication);
impl Default for GuestHistoryWire {
    fn default() -> Self {
        Self(Publication::Pending)
    }
}

impl GuestHistoryWire {
    fn build(
        grid: &PlanetGrid,
        volume: &VolumeRound,
        home: &HomeBase,
        campaign: Option<&FrozenCampaignProfile>,
        archive: &HistoryArchive,
    ) -> Result<Self, String> {
        let stamp = Stamp::for_world(grid, volume, home, campaign, archive.latest_tick())?;
        if archive.latest_receipt() != stamp.receipt {
            return Err("E125 guest archive not the last confirmed receipt".into());
        }
        archive.verified_world_tail(grid, volume)?;
        let bytes = match archive.encode_guest_preview(MAX_GUEST_ARCHIVE_BYTES) {
            Ok(b) => b,
            Err(_) => {
                return Ok(Self(Publication::Unavailable {
                    stamp,
                    reason: ShareFailure::TooLarge,
                }));
            }
        };
        let digest = checksum(&bytes);
        Ok(Self(Publication::Ready {
            stamp,
            bytes: BoundedArchive(bytes),
            digest,
        }))
    }
    fn open(
        &self,
        grid: &PlanetGrid,
        volume: &VolumeRound,
        home: &HomeBase,
        campaign: Option<&FrozenCampaignProfile>,
    ) -> Result<Option<HistoryArchive>, String> {
        let Publication::Ready {
            stamp,
            bytes,
            digest,
        } = &self.0
        else {
            return Ok(None);
        };
        if !stamp.matches(grid, volume, home, campaign)
            || bytes.0.len() > MAX_GUEST_ARCHIVE_BYTES
            || checksum(&bytes.0) != *digest
        {
            return Err("E125 obsolete or damaged guest history witness".into());
        }
        let archive = HistoryArchive::decode(&bytes.0)?;
        if archive.latest_tick() != stamp.final_tick || archive.latest_receipt() != stamp.receipt {
            return Err("E125 host archive stamp/receipt mismatch".into());
        }
        archive.verified_world_tail(grid, volume)?;
        // Never advance this host-captured final tick to a later heartbeat.
        Ok(Some(archive))
    }

    /// Optional transport overflow fallback for the coordinator: if the
    /// existing snapshot envelope is already near its hard budget, replace
    /// only this presentation state in the *outgoing typed list*, then retry
    /// the core snapshot unchanged. A missing preview never loses gameplay
    /// or the host archive, and the registry key is never omitted.
    pub(crate) fn suppress_outgoing_share(blobs: &mut [crate::session::types::StateBlob]) -> bool {
        for b in blobs.iter_mut().filter(|b| b.key == "e125_guest_history") {
            if let Ok(Self(Publication::Ready { stamp, .. })) =
                postcard::from_bytes::<Self>(&b.data)
            {
                if let Ok(bytes) = postcard::to_stdvec(&Self(Publication::Unavailable {
                    stamp,
                    reason: ShareFailure::TooLarge,
                })) {
                    b.data = bytes;
                    return true;
                }
            }
        }
        false
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum GuestHistoryStatus {
    #[default]
    Waiting,
    Ready,
    TooLarge,
    Unavailable,
}

#[derive(Resource, Default)]
pub(super) struct GuestHistoryView {
    epoch: Option<u64>,
    verified_at_tick: u64,
    receipt: Option<u64>,
    status: GuestHistoryStatus,
    archive: Option<HistoryArchive>,
}
impl GuestHistoryView {
    pub(super) fn status(&self, epoch: u64) -> GuestHistoryStatus {
        if self.epoch == Some(epoch) {
            self.status
        } else {
            GuestHistoryStatus::Waiting
        }
    }
    pub(super) fn archive(&self, epoch: u64) -> Option<&HistoryArchive> {
        if self.status(epoch) == GuestHistoryStatus::Ready {
            self.archive.as_ref()
        } else {
            None
        }
    }
    fn clear(&mut self) {
        if self.epoch.is_some() || self.archive.is_some() {
            *self = Self::default();
        }
    }
}

pub(super) struct GuestHistoryPlugin;
impl Plugin for GuestHistoryPlugin {
    fn build(&self, app: &mut App) {
        app.replicate_transient::<GuestHistoryWire>("e125_guest_history")
            .init_resource::<GuestHistoryView>()
            .add_systems(
                FixedUpdate,
                publish_host_victory
                    .after(SimSet::AfterThaw)
                    .before(SimSet::Output)
                    .run_if(in_state(GameState::Playing)),
            )
            .add_systems(Update, refresh_guest.before(super::show_victory));
    }
}

// One bounded serialization attempt per real host victory/epoch/receipt.
// It runs after both the confirmed history and Victory logic and before
// StateSender's authenticated atomic capture. A guest NEVER writes the wire.
fn publish_host_victory(
    role: Res<Role>,
    epoch: Res<SnapshotEpoch>,
    victory: Res<Victory>,
    grid: Option<Res<PlanetGrid>>,
    ice: Option<Res<IceWorld>>,
    home: Option<Res<HomeBase>>,
    campaign: Option<Res<FrozenCampaignProfile>>,
    history: Res<HistoryRuntime>,
    mut wire: ResMut<GuestHistoryWire>,
    mut attempted: Local<Option<(u64, Option<u64>)>>,
) {
    if *role == Role::Guest {
        *attempted = None;
        return;
    }
    let data = (|| {
        if *role != Role::Host || !victory.won {
            return None;
        }
        let ice = ice.as_deref()?;
        if !ice.all_complete() {
            return None;
        }
        Some((grid.as_deref()?, ice.volume()?, home.as_deref()?))
    })();
    let Some((grid, volume, home)) = data else {
        *attempted = None;
        wire.set_if_neq(GuestHistoryWire::default());
        return;
    };
    let key = (epoch.0, volume.accounting.last_seq());
    if *attempted == Some(key) {
        return;
    }
    // New load/session cannot serve an old witness, even if tick/seed repeat.
    wire.set_if_neq(GuestHistoryWire::default());
    let archive = history.archive(epoch.0);
    // A real loaded victory may bind the recorder next simulation tick.
    // Wait for that instead of inventing a complete previous timeline.
    if archive.is_none() && history.error(epoch.0).is_none() {
        return;
    }
    *attempted = Some(key);
    let fallback = || {
        Stamp::for_world(
            grid,
            volume,
            home,
            campaign.as_deref(),
            volume.simulation_tick,
        )
        .map(|stamp| {
            GuestHistoryWire(Publication::Unavailable {
                stamp,
                reason: ShareFailure::NoConfirmedHistory,
            })
        })
        .unwrap_or_default()
    };
    let next = archive
        .map(|a| GuestHistoryWire::build(grid, volume, home, campaign.as_deref(), a))
        .unwrap_or_else(|| Err("E125 authoritative host archive unavailable".into()));
    match next {
        Ok(next) => {
            wire.set_if_neq(next);
        }
        Err(e) => {
            warn!("E125 guest witness unavailable: {e}");
            wire.set_if_neq(fallback());
        }
    };
}

fn refresh_guest(
    state: Res<State<GameState>>,
    role: Res<Role>,
    local: Option<Res<LocalPlayer>>,
    net: Option<Res<NetStatus>>,
    epoch: Res<SnapshotEpoch>,
    victory: Res<Victory>,
    grid: Option<Res<PlanetGrid>>,
    ice: Option<Res<IceWorld>>,
    home: Option<Res<HomeBase>>,
    campaign: Option<Res<FrozenCampaignProfile>>,
    wire: Res<GuestHistoryWire>,
    mut view: ResMut<GuestHistoryView>,
) {
    let ready = (|| {
        if *state.get() != GameState::Playing
            || *role != Role::Guest
            || local.as_deref().map(|p| p.0) != Some(PlayerId::GUEST)
            || net.as_deref() != Some(&NetStatus::Connected)
            || !victory.won
        {
            return None;
        }
        let ice = ice.as_deref()?;
        if !ice.all_complete() {
            return None;
        }
        Some((grid.as_ref()?, ice.volume()?, home.as_ref()?))
    })();
    let Some((grid, volume, home)) = ready else {
        view.clear();
        return;
    };
    // Decode/validate at most once per actual incoming wire change, confirmed
    // accounting change, or local snapshot epoch. Idle heartbeat ticks do not
    // rebuild the archive or update UI. Epoch is local, not compared to the
    // host's unrelated numeric epoch. Only authenticated state enters wire.
    if view.epoch == Some(epoch.0)
        && view.receipt == volume.accounting.last_seq()
        && view.verified_at_tick <= volume.simulation_tick
        && !wire.is_changed()
        && !grid.is_changed()
        && !home.is_changed()
        && !campaign.as_ref().is_some_and(|p| p.is_changed())
    {
        return;
    }
    let (status, archive) = match &wire.0 {
        Publication::Pending => (GuestHistoryStatus::Waiting, None),
        Publication::Unavailable { stamp, reason }
            if stamp.matches(grid, volume, home, campaign.as_deref()) =>
        {
            (
                match reason {
                    ShareFailure::TooLarge => GuestHistoryStatus::TooLarge,
                    ShareFailure::NoConfirmedHistory => GuestHistoryStatus::Unavailable,
                },
                None,
            )
        }
        _ => match wire.open(grid, volume, home, campaign.as_deref()) {
            Ok(Some(a)) => (GuestHistoryStatus::Ready, Some(a)),
            _ => (GuestHistoryStatus::Unavailable, None),
        },
    };
    *view = GuestHistoryView {
        epoch: Some(epoch.0),
        verified_at_tick: volume.simulation_tick,
        receipt: volume.accounting.last_seq(),
        status,
        archive,
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{
            Balancing,
            strata::{ToolFamily, WorldSeed},
        },
        economy::ledger::Ledger,
        planet::excavation::VolumeHit,
        save::format_v4::VolumeSave,
        session::{
            Replication,
            types::{Cause, HexId, HitShape, SurfaceHit},
        },
        tools::thermal::ThermalHit,
        victory::timelapse::{HistoryRecorder, MilestoneKind, Playback},
    };
    use bevy::math::DVec3;
    fn heat(dir: DVec3, player: PlayerId, radius_m: f64) -> VolumeHit {
        let thermal = ThermalHit {
            family: ToolFamily::Plasma,
            energy_uj: 1_000_000_000_000,
        };
        VolumeHit {
            thermal,
            surface: SurfaceHit {
                cause: Cause::Player(player),
                shape: HitShape::Disc {
                    center: dir,
                    radius_m,
                },
                max_area_m2: None,
                thermal: Some(thermal),
            },
        }
    }
    struct Fixture {
        values: Balancing,
        grid: PlanetGrid,
        home: HomeBase,
        host: VolumeRound,
        ledger: Ledger,
        archive: HistoryArchive,
        first: u64,
        second: u64,
        a: HexId,
        b: HexId,
    }
    fn fixture() -> Fixture {
        let (mut values, strata) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.;
        values.welt.hex_ziel_m2 = 25.;
        let profile = strata.unwrap().freeze(WorldSeed(77), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut host = VolumeRound::new(profile, &grid, &home).unwrap();
        let mut ledger = Ledger::default();
        let mut history = HistoryRecorder::begin(&grid, &host).unwrap();
        let a = HexId(0);
        let b = grid.hex_at(-grid.center(a));
        let (r, paid) = host
            .process(
                &grid,
                &values,
                &mut ledger,
                &[heat(grid.center(a), PlayerId::HOST, 0.08)],
            )
            .unwrap();
        assert!(paid.is_some());
        assert!(history.record_confirmed(&host, &r, paid.as_ref()).unwrap());
        let first = host.simulation_tick;
        // Exact already-proven E125 real seed77 receipt route: keep eight
        // actual empty confirmed ticks, then expand the original footprint
        // into new cells and work the independent opposite field.
        for _ in 0..8 {
            let (r, paid) = host.process(&grid, &values, &mut ledger, &[]).unwrap();
            assert!(paid.is_none());
            assert!(!history.record_confirmed(&host, &r, paid.as_ref()).unwrap());
        }
        let (r, paid) = host
            .process(
                &grid,
                &values,
                &mut ledger,
                &[
                    heat(grid.center(a), PlayerId::HOST, 0.16),
                    heat(grid.center(b), PlayerId::GUEST, 0.12),
                ],
            )
            .unwrap();
        assert!(
            paid.is_some()
                && r.deltas.iter().any(|d| d.hex == a)
                && r.deltas.iter().any(|d| d.hex == b)
        );
        assert!(history.record_confirmed(&host, &r, paid.as_ref()).unwrap());
        let second = host.simulation_tick;
        let archive = history.snapshot();
        Fixture {
            values,
            grid,
            home,
            host,
            ledger,
            archive,
            first,
            second,
            a,
            b,
        }
    }
    fn detached(f: &Fixture) -> VolumeRound {
        let saved = VolumeSave::from_excavation(
            &f.host.profile,
            &f.host.excavation,
            &f.host.accounting,
            f.host.simulation_tick,
        )
        .unwrap();
        let mut guest = VolumeRound::new(f.host.profile.clone(), &f.grid, &f.home).unwrap();
        guest.excavation = saved.stage_generated_excavation(&f.grid, &guest).unwrap();
        guest.accounting = saved.accounting;
        guest.simulation_tick = saved.simulation_tick;
        guest
    }

    #[test]
    fn e125_guest_actual_paid_receipts_and_transient_registry_rejoin() {
        let f = fixture();
        let untouched = f.archive.encode_bounded(48 << 20).unwrap();
        let before = (
            f.host.simulation_tick,
            f.host.removed_m3(),
            f.host.accounting.clone(),
            f.ledger.earned,
        );
        let wire = GuestHistoryWire::build(&f.grid, &f.host, &f.home, None, &f.archive).unwrap();
        let mut host = App::new();
        host.replicate_transient::<GuestHistoryWire>("e125_guest_history");
        host.world_mut().insert_resource(wire);
        let blobs = Replication::encode_all(host.world());
        assert_eq!(blobs.len(), 1);
        assert!(Replication::encode_persistent(host.world()).is_empty());
        let mut guest = App::new();
        guest.replicate_transient::<GuestHistoryWire>("e125_guest_history");
        let mut prepared = Replication::prepare_all(guest.world(), &blobs).unwrap();
        Replication::install_prepared(guest.world_mut(), &mut prepared);
        let mut installed = detached(&f);
        let incoming = guest.world().resource::<GuestHistoryWire>();
        let archive = incoming
            .open(&f.grid, &installed, &f.home, None)
            .unwrap()
            .unwrap();
        let mut play = Playback::new(archive).unwrap();
        assert!(play.jump(MilestoneKind::FirstRecordedThaw));
        assert_eq!(play.tick(), f.first);
        assert_eq!(
            play.exact_field_state(f.a),
            f.archive.fields_at(f.first)[&f.a]
        );
        assert!(play.jump(MilestoneKind::FirstParallelFronts));
        assert_eq!(play.tick(), f.second);
        assert_eq!(
            play.exact_field_state(f.b),
            f.archive.fields_at(f.second)[&f.b]
        );
        // Genuine rejoin snapshot installs the same typed bytes into another
        // detached world. A later *confirmed empty* tick does not extend the
        // immutable host-captured final timeline.
        let mut ledger = f.ledger.clone();
        let (_, receipt) = installed
            .process(&f.grid, &f.values, &mut ledger, &[])
            .unwrap();
        assert!(receipt.is_none());
        let later = incoming
            .open(&f.grid, &installed, &f.home, None)
            .unwrap()
            .unwrap();
        assert_eq!(later.latest_tick(), f.second);
        assert_eq!(later.fields_at(f.second), f.archive.fields_at(f.second));
        // A different actual identity and a further real paid receipt both
        // invalidate the older witness rather than opening a wrong map.
        let mut other_home = f.home.clone();
        other_home.forward = -other_home.forward;
        assert!(
            incoming
                .open(&f.grid, &installed, &other_home, None)
                .is_err()
        );
        let (_, paid) = installed
            .process(
                &f.grid,
                &f.values,
                &mut ledger,
                &[heat(f.grid.center(f.a), PlayerId::HOST, 0.30)],
            )
            .unwrap();
        assert!(paid.is_some());
        assert!(incoming.open(&f.grid, &installed, &f.home, None).is_err());
        assert_eq!(untouched, f.archive.encode_bounded(48 << 20).unwrap());
        assert_eq!(
            before,
            (
                f.host.simulation_tick,
                f.host.removed_m3(),
                f.host.accounting.clone(),
                f.ledger.earned
            )
        );
    }

    #[test]
    fn e125_guest_actual_archive_bounds_digest_and_optional_transport_fallback() {
        let f = fixture();
        let good = GuestHistoryWire::build(&f.grid, &f.host, &f.home, None, &f.archive).unwrap();
        assert!(f.archive.encode_guest_preview(12).is_err());
        let mut wrong = good.clone();
        if let Publication::Ready { bytes, .. } = &mut wrong.0 {
            bytes.0[0] ^= 1;
        } else {
            panic!("bounded actual history should fit")
        }
        assert!(wrong.open(&f.grid, &f.host, &f.home, None).is_err());
        let mut blobs = vec![crate::session::types::StateBlob {
            key: "e125_guest_history".into(),
            data: postcard::to_stdvec(&good).unwrap(),
        }];
        assert!(GuestHistoryWire::suppress_outgoing_share(&mut blobs));
        let suppressed: GuestHistoryWire = postcard::from_bytes(&blobs[0].data).unwrap();
        assert!(matches!(
            suppressed.0,
            Publication::Unavailable {
                reason: ShareFailure::TooLarge,
                ..
            }
        ));
        assert_eq!(blobs[0].key, "e125_guest_history");
        assert!(
            suppressed
                .open(&f.grid, &f.host, &f.home, None)
                .unwrap()
                .is_none()
        );
        let oversize = BoundedArchive(vec![0; MAX_GUEST_ARCHIVE_BYTES + 1]);
        assert!(postcard::to_stdvec(&oversize).is_err());
        let encoded = postcard::to_stdvec(&oversize.0).unwrap();
        assert!(postcard::from_bytes::<BoundedArchive>(&encoded).is_err());
    }

    #[test]
    fn e125_guest_incomplete_world_even_with_victory_flag_never_enables_or_reuses_archive() {
        let f = fixture();
        let wire = GuestHistoryWire::build(&f.grid, &f.host, &f.home, None, &f.archive).unwrap();
        let mut app = App::new();
        let mut ice = IceWorld::new(&f.grid, f.host.profile.abschluss_prozent);
        ice.install_volume(detached(&f));
        assert!(!ice.all_complete());
        app.insert_resource(State::new(GameState::Playing))
            .insert_resource(Role::Guest)
            .insert_resource(LocalPlayer(PlayerId::GUEST))
            .insert_resource(NetStatus::Connected)
            .insert_resource(SnapshotEpoch(55))
            .insert_resource(Victory {
                won: true,
                final_money: f.ledger.earned,
            })
            .insert_resource(f.grid)
            .insert_resource(f.home)
            .insert_resource(ice)
            .insert_resource(wire)
            .insert_resource(GuestHistoryView {
                epoch: Some(54),
                verified_at_tick: f.second,
                receipt: None,
                status: GuestHistoryStatus::Ready,
                archive: Some(f.archive),
            })
            .add_systems(Update, refresh_guest);
        app.update();
        let view = app.world().resource::<GuestHistoryView>();
        assert!(view.archive(55).is_none());
        assert!(view.archive(54).is_none());
        assert_eq!(view.status(55), GuestHistoryStatus::Waiting);
    }
}
