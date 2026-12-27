//! E156: one immutable provenance/identity for the existing simulation.
//!
//! The save and network owners embed this versioned DTO beside their actual
//! validated world snapshot. It is not a second simulation, a Steam unlock,
//! or a trust claim about locally edited files. Old saves with no metadata
//! remain playable, explicitly locked. No local graphics/UI values enter it.
use crate::{
    balancing::{
        Balancing,
        strata::{GeneratorVersion, WorldProfile, WorldSeed},
    },
    session::FrozenCampaignProfile,
    test_world::{Context, Mode as TestMode},
};
use bevy::prelude::Resource;
use serde::{Deserialize, Serialize};

const MAGIC: &[u8; 4] = b"WM01";
const REVISION_MAGIC: &[u8; 4] = b"RV01";
pub const MAX_MODE_BYTES: usize = 1024;
/// Version of the official *rules profile*, separate from this DTO version,
/// the save format and the geometry algorithm. Keep prior official reference
/// bytes in a future registry before admitting prior versions as official.
pub const PROFILE_VERSION: u32 = 1;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorldMode {
    Campaign,
    Freeplay,
    Sandbox,
}
impl WorldMode {
    pub const fn key(self) -> &'static str {
        match self {
            Self::Campaign => "campaign",
            Self::Freeplay => "freeplay",
            Self::Sandbox => "sandbox",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    OfficialCampaign,
    Freeplay,
    CustomRules,
    Sandbox,
    Review,
    Demo,
    LegacyV4,
    LegacyArchive,
    Unknown,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transition {
    Fresh,
    LegacyImport,
    Copy,
    Reset,
    Prestige,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LegacySource {
    V4Standalone,
    CampaignArchiveWithoutMode,
    Unknown,
}

/// Stable random identity, independent of seed, filename, local settings or
/// account. The existing campaign container may separately own CampaignId and
/// PlanetId; these identify different layers of the same saved world.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldId([u8; 16]);
impl WorldId {
    fn new() -> Result<Self, String> {
        let mut bytes = [0; 16];
        getrandom::fill(&mut bytes).map_err(|e| format!("Welt-ID: {e}"))?;
        Self::checked(bytes)
    }
    pub fn checked(bytes: [u8; 16]) -> Result<Self, String> {
        if bytes == [0; 16] {
            Err("Welt-ID ist leer.".into())
        } else {
            Ok(Self(bytes))
        }
    }
    pub fn bytes(self) -> [u8; 16] {
        self.0
    }
    pub fn hex(self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Stable additive lock bits. They are only ever unioned on descendants and
/// rejoin. A missing component is *not* permission to unlock anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct Locks(u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LockReason {
    Freeplay,
    CustomRules,
    Sandbox,
    Review,
    Demo,
    LegacyOrigin,
    UnknownOrigin,
    Copy,
    UnknownProfile,
    UnverifiedPrestige,
}
impl LockReason {
    const ALL: [Self; 10] = [
        Self::Freeplay,
        Self::CustomRules,
        Self::Sandbox,
        Self::Review,
        Self::Demo,
        Self::LegacyOrigin,
        Self::UnknownOrigin,
        Self::Copy,
        Self::UnknownProfile,
        Self::UnverifiedPrestige,
    ];
    const fn bit(self) -> u32 {
        match self {
            Self::Freeplay => 1 << 0,
            Self::CustomRules => 1 << 1,
            Self::Sandbox => 1 << 2,
            Self::Review => 1 << 3,
            Self::Demo => 1 << 4,
            Self::LegacyOrigin => 1 << 5,
            Self::UnknownOrigin => 1 << 6,
            Self::Copy => 1 << 7,
            Self::UnknownProfile => 1 << 8,
            Self::UnverifiedPrestige => 1 << 9,
        }
    }
}
impl Locks {
    pub fn contains(self, reason: LockReason) -> bool {
        self.0 & reason.bit() != 0
    }
    pub fn reasons(self) -> impl Iterator<Item = LockReason> {
        LockReason::ALL
            .into_iter()
            .filter(move |r| self.contains(*r))
    }
    pub fn is_locked(self) -> bool {
        self.0 != 0
    }
    fn insert(&mut self, reason: LockReason) {
        self.0 |= reason.bit();
    }
    fn union(&mut self, other: Self) {
        self.0 |= other.0;
    }
    fn includes(self, old: Self) -> bool {
        self.0 & old.0 == old.0
    }
    fn valid(self) -> bool {
        self.0 & !((1 << 10) - 1) == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Digest {
    len: u32,
    checksum: u64,
}
impl Digest {
    fn from_bytes(raw: &[u8]) -> Result<Self, String> {
        Ok(Self {
            len: u32::try_from(raw.len()).map_err(|_| "Regelprofil ist zu groß.")?,
            checksum: crate::save::depth::checksum(raw),
        })
    }
}
/// Canonical digest/length pairs are corruption and mismatch checks, not
/// authentication. Official-rule admission also compares the *actual* full
/// authoritative canonical bytes against the compiled official rules.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleIdentity {
    profile_version: u32,
    seed: WorldSeed,
    generator: Option<GeneratorVersion>,
    balance: Digest,
    volume: Option<Digest>,
    campaign: Option<Digest>,
}
impl RuleIdentity {
    pub fn profile_version(&self) -> u32 {
        self.profile_version
    }
    pub fn seed(&self) -> WorldSeed {
        self.seed
    }
    pub fn generator(&self) -> Option<GeneratorVersion> {
        self.generator
    }
    pub fn has_campaign_rules(&self) -> bool {
        self.campaign.is_some()
    }
}

/// Use only the actual host or fully validated detached save/network facts.
/// Local TOML rereads, filenames and user-facing profile names are not sources
/// of authority for a world that already exists.
#[derive(Clone, Copy)]
pub struct Rules<'a> {
    pub seed: WorldSeed,
    pub balancing: &'a Balancing,
    pub volume: Option<&'a WorldProfile>,
    pub campaign: Option<&'a FrozenCampaignProfile>,
}
impl Rules<'_> {
    fn canonical(&self) -> Result<CanonicalRules, String> {
        self.balancing.validate()?;
        if self.campaign.is_some() && self.volume.is_none() {
            return Err("Kampagnenregeln erfordern ein echtes Volumenprofil.".into());
        }
        let volume = self
            .volume
            .map(|p| {
                p.validate()?;
                p.strata.validate_homebase(&self.balancing.homebase)?;
                p.strata.validate_catalog(self.balancing)?;
                let w = &self.balancing.welt;
                if p.seed != self.seed
                    || p.radius_m != f64::from(w.radius_m)
                    || p.hex_ziel_m2 != w.hex_ziel_m2
                    || p.abschluss_prozent != w.abschluss_prozent
                    || p.gasfeld_chance_pro_hex != w.gasfeld_chance_pro_hex
                {
                    return Err(
                        "Weltprofil passt nicht zu Seed und autoritativen Regelwerten.".into(),
                    );
                }
                postcard::to_stdvec(p).map_err(|e| e.to_string())
            })
            .transpose()?;
        let campaign = self
            .campaign
            .map(FrozenCampaignProfile::encode)
            .transpose()?;
        let balance = postcard::to_stdvec(self.balancing).map_err(|e| e.to_string())?;
        let identity = RuleIdentity {
            profile_version: PROFILE_VERSION,
            seed: self.seed,
            generator: self.volume.map(|p| p.strata.generator_version),
            balance: Digest::from_bytes(&balance)?,
            volume: volume.as_deref().map(Digest::from_bytes).transpose()?,
            campaign: campaign.as_deref().map(Digest::from_bytes).transpose()?,
        };
        Ok(CanonicalRules {
            identity,
            balance,
            volume,
            campaign,
        })
    }
}
struct CanonicalRules {
    identity: RuleIdentity,
    balance: Vec<u8>,
    volume: Option<Vec<u8>>,
    campaign: Option<Vec<u8>>,
}
impl CanonicalRules {
    fn official(&self) -> Result<bool, String> {
        Ok(self.campaign.is_some() && self.volume.is_some() && self.uses_stock_rules()?)
    }
    fn uses_stock_rules(&self) -> Result<bool, String> {
        // This compiled baseline cannot be replaced by a modified local TOML
        // or a custom profile masquerading under the official name.
        let bundle = Balancing::parse_campaign_bundle(include_str!("../../assets/balancing.toml"))?;
        let defaults = bundle.require_campaign()?.clone();
        let official_fragment = crate::balancing::campaign::CampaignSettings::parse_fragment(
            include_str!("../../assets/campaign-profiles/standard.toml"),
        )?;
        if defaults != official_fragment {
            return Err("Offizielles Kampagnenprofil nicht eindeutig versioniert.".into());
        }
        let campaign = FrozenCampaignProfile::freeze(defaults)?;
        let volume = bundle
            .strata
            .as_ref()
            .ok_or("Offizielle Volumenregeln fehlen.")?
            .freeze(self.identity.seed, &bundle.values.welt)?;
        let default_volume = postcard::to_stdvec(&volume).map_err(|e| e.to_string())?;
        let default_campaign = campaign.encode()?;
        Ok(
            self.balance == postcard::to_stdvec(&bundle.values).map_err(|e| e.to_string())?
                && self.volume.as_ref().is_none_or(|v| v == &default_volume)
                && self
                    .campaign
                    .as_ref()
                    .is_none_or(|c| c == &default_campaign),
        )
    }
}
fn test_origin(ctx: &Context) -> Option<(Origin, LockReason)> {
    match ctx.mode() {
        TestMode::Normal => None,
        TestMode::Sandbox => Some((Origin::Sandbox, LockReason::Sandbox)),
        TestMode::Review => Some((Origin::Review, LockReason::Review)),
        TestMode::Demo => Some((Origin::Demo, LockReason::Demo)),
    }
}
fn required_locks(mode: WorldMode, origin: Origin, transition: Transition) -> Locks {
    let mut locks = Locks::default();
    match mode {
        WorldMode::Campaign => {}
        WorldMode::Freeplay => locks.insert(LockReason::Freeplay),
        WorldMode::Sandbox => locks.insert(LockReason::Sandbox),
    }
    match origin {
        Origin::OfficialCampaign => {}
        Origin::Freeplay => locks.insert(LockReason::Freeplay),
        Origin::CustomRules => locks.insert(LockReason::CustomRules),
        Origin::Sandbox => locks.insert(LockReason::Sandbox),
        Origin::Review => locks.insert(LockReason::Review),
        Origin::Demo => locks.insert(LockReason::Demo),
        Origin::LegacyV4 | Origin::LegacyArchive => locks.insert(LockReason::LegacyOrigin),
        Origin::Unknown => locks.insert(LockReason::UnknownOrigin),
    }
    if transition == Transition::Copy {
        locks.insert(LockReason::Copy);
    }
    locks
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreationGate {
    Ready,
    ChooseExplicitFreeplay,
    NeedsMarkedSandbox,
}
/// Display this before creating a world. Recompute it at creation; the preview
/// is not a transferable authorization and has no world identity yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModePreview {
    pub requested: WorldMode,
    pub mode: WorldMode,
    pub origin: Origin,
    pub gate: CreationGate,
    pub locks: Locks,
    pub profile_id: Option<String>,
    pub rules: RuleIdentity,
}
impl ModePreview {
    pub fn prospectively_eligible(&self) -> bool {
        self.gate == CreationGate::Ready
            && self.mode == WorldMode::Campaign
            && self.origin == Origin::OfficialCampaign
            && !self.locks.is_locked()
    }
    pub fn inspect(requested: WorldMode, rules: Rules<'_>, ctx: &Context) -> Result<Self, String> {
        let actual = rules.canonical()?;
        let official = actual.official()?;
        let (mode, origin, gate) = if let Some((origin, _)) = test_origin(ctx) {
            (WorldMode::Sandbox, origin, CreationGate::Ready)
        } else {
            match requested {
                WorldMode::Campaign if official => (
                    WorldMode::Campaign,
                    Origin::OfficialCampaign,
                    CreationGate::Ready,
                ),
                WorldMode::Campaign => (
                    WorldMode::Freeplay,
                    Origin::CustomRules,
                    CreationGate::ChooseExplicitFreeplay,
                ),
                WorldMode::Freeplay => (
                    WorldMode::Freeplay,
                    if actual.uses_stock_rules()? {
                        Origin::Freeplay
                    } else {
                        Origin::CustomRules
                    },
                    CreationGate::Ready,
                ),
                WorldMode::Sandbox => (
                    WorldMode::Sandbox,
                    Origin::Sandbox,
                    CreationGate::NeedsMarkedSandbox,
                ),
            }
        };
        Ok(Self {
            requested,
            mode,
            origin,
            gate,
            locks: required_locks(mode, origin, Transition::Fresh),
            profile_id: rules.campaign.map(|p| p.settings().profil_id.clone()),
            rules: actual.identity,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct ModeWire {
    id: WorldId,
    root: WorldId,
    parent: Option<WorldId>,
    mode: WorldMode,
    origin: Origin,
    transition: Transition,
    rules: RuleIdentity,
    locks: Locks,
}
impl ModeWire {
    fn validate_shape(&self) -> Result<(), String> {
        WorldId::checked(self.id.bytes())?;
        WorldId::checked(self.root.bytes())?;
        if let Some(parent) = self.parent {
            WorldId::checked(parent.bytes())?;
            if self.id == parent || self.id == self.root {
                return Err("Ungültige Welt-Abstammung.".into());
            }
        } else if self.root != self.id {
            return Err("Fehlende Eltern-Welt-ID.".into());
        }
        if (self.parent.is_none())
            != matches!(
                self.transition,
                Transition::Fresh | Transition::LegacyImport
            )
        {
            return Err("Welt-Herkunft und Eltern-ID widersprechen sich.".into());
        }
        if self.rules.profile_version == 0
            || self.rules.generator.is_some() != self.rules.volume.is_some()
            || self.rules.campaign.is_some() && self.rules.volume.is_none()
        {
            return Err("Ungültige Welt-Regelidentität.".into());
        }
        if !self.locks.valid()
            || !self
                .locks
                .includes(required_locks(self.mode, self.origin, self.transition))
        {
            return Err("Welt-Erfolgssperre fehlt oder ist widersprüchlich.".into());
        }
        if self.mode == WorldMode::Campaign && self.origin != Origin::OfficialCampaign {
            return Err("Kampagne ohne bestätigte originale Kampagnen-Herkunft.".into());
        }
        if self.mode == WorldMode::Campaign && self.rules.campaign.is_none() {
            return Err("Kampagne ohne eingefrorenes Profil.".into());
        }
        Ok(())
    }
}

/// Monotone same-world authority head, independent of local SnapshotEpoch and
/// of the official rules-format version. Revision zero preserves WM01 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleRevisionHead {
    pub world_id: WorldId,
    pub revision: u64,
    pub effective_tick: u64,
    pub profile_hash: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct RuleRevision {
    serial: u64,
    effective_tick: u64,
    previous_balance: Digest,
}
impl RuleIdentity {
    fn same_frozen_world(&self, other: &Self) -> bool {
        self.profile_version == other.profile_version
            && self.seed == other.seed
            && self.generator == other.generator
            && self.volume == other.volume
            && self.campaign == other.campaign
    }
}

/// Sole authoritative eligibility provenance. Do not construct by deserializing
/// a Resource directly: use restore_snapshot to validate against the actual
/// frozen world and marked context before commit / RoundSetup.
#[derive(Resource, Clone, Debug, PartialEq, Eq)]
pub struct ModeRecord(ModeWire, Option<RuleRevision>);
impl ModeRecord {
    pub fn create(preview: &ModePreview, rules: Rules<'_>, ctx: &Context) -> Result<Self, String> {
        let checked = ModePreview::inspect(preview.requested, rules, ctx)?;
        if &checked != preview {
            return Err("Regeln seit Modusvorschau verändert. Neu bestätigen.".into());
        }
        if checked.gate != CreationGate::Ready {
            return Err(match checked.gate {
                CreationGate::ChooseExplicitFreeplay => {
                    "Eigene Werte erfordern ausdrücklich eine getrennte Freeplay-Welt."
                }
                CreationGate::NeedsMarkedSandbox => {
                    "Sandbox erfordert die isolierte, markierte Testwelt."
                }
                CreationGate::Ready => unreachable!(),
            }
            .into());
        }
        let id = WorldId::new()?;
        Self::checked(ModeWire {
            id,
            root: id,
            parent: None,
            mode: checked.mode,
            origin: checked.origin,
            transition: Transition::Fresh,
            rules: checked.rules,
            locks: checked.locks,
        })
    }
    fn checked(wire: ModeWire) -> Result<Self, String> {
        wire.validate_shape()?;
        Ok(Self(wire, None))
    }
    pub fn from_legacy(
        source: LegacySource,
        rules: Rules<'_>,
        ctx: &Context,
    ) -> Result<Self, String> {
        let id = WorldId::new()?;
        let origin = match source {
            LegacySource::V4Standalone => Origin::LegacyV4,
            LegacySource::CampaignArchiveWithoutMode => Origin::LegacyArchive,
            LegacySource::Unknown => Origin::Unknown,
        };
        let mode = if ctx.is_isolated() {
            WorldMode::Sandbox
        } else {
            WorldMode::Freeplay
        };
        let mut locks = required_locks(mode, origin, Transition::LegacyImport);
        if let Some((_, reason)) = test_origin(ctx) {
            locks.insert(reason);
        }
        Self::checked(ModeWire {
            id,
            root: id,
            parent: None,
            mode,
            origin,
            transition: Transition::LegacyImport,
            rules: rules.canonical()?.identity,
            locks,
        })
    }
    pub fn id(&self) -> WorldId {
        self.0.id
    }
    pub fn lineage_root(&self) -> WorldId {
        self.0.root
    }
    pub fn parent(&self) -> Option<WorldId> {
        self.0.parent
    }
    pub fn mode(&self) -> WorldMode {
        self.0.mode
    }
    pub fn origin(&self) -> Origin {
        self.0.origin
    }
    pub fn transition(&self) -> Transition {
        self.0.transition
    }
    pub fn rules(&self) -> &RuleIdentity {
        &self.0.rules
    }
    pub fn locks(&self) -> Locks {
        self.0.locks
    }
    pub fn revision_head(&self) -> RuleRevisionHead {
        RuleRevisionHead {
            world_id: self.id(),
            revision: self.1.map_or(0, |r| r.serial),
            effective_tick: self.1.map_or(0, |r| r.effective_tick),
            profile_hash: self.0.rules.balance.checksum,
        }
    }
    pub fn validate_revision_tick(&self, volume_tick: u64) -> Result<(), String> {
        if self.revision_head().effective_tick > volume_tick {
            return Err("Regelrevision liegt nach dem bestätigten Welt-Tick.".into());
        }
        Ok(())
    }
    fn validate_revision(&self) -> Result<(), String> {
        if let Some(revision) = self.1 {
            if !matches!(self.mode(), WorldMode::Freeplay | WorldMode::Sandbox)
                || self.0.rules.profile_version != PROFILE_VERSION
                || !self.0.locks.contains(LockReason::CustomRules)
                || revision.serial == 0
                || revision.effective_tick < revision.serial
                || revision.previous_balance.len == 0
                || revision.previous_balance == self.0.rules.balance
            {
                return Err("Ungültiger Regelrevisionskopf.".into());
            }
        }
        Ok(())
    }
    /// Only the checked E159/E161 session authority calls this. It preserves
    /// origin, stable ID, parent and all old locks. No edit to immutable volume
    /// or campaign facts can enter a same-world revision.
    pub(super) fn revise_validated(
        &self,
        previous: Rules<'_>,
        next: Rules<'_>,
        tick: u64,
        ctx: &Context,
    ) -> Result<Self, String> {
        if Self::restore_snapshot(&self.encode_snapshot()?, previous, ctx)? != *self
            || !matches!(self.mode(), WorldMode::Freeplay | WorldMode::Sandbox)
            || self.prospectively_eligible()
            || self.0.rules.profile_version != PROFILE_VERSION
        {
            return Err(
                "Nur aktive gesperrte Freeplay-/Sandbox-Welt mit bekannter Herkunft änderbar."
                    .into(),
            );
        }
        let identity = next.canonical()?.identity;
        if !self.0.rules.same_frozen_world(&identity)
            || identity.balance == self.0.rules.balance
            || tick <= self.revision_head().effective_tick
        {
            return Err(
                "Regeländerung leer, veraltet oder verändert eingefrorene Weltmerkmale.".into(),
            );
        }
        let mut next_record = self.clone();
        next_record.1 = Some(RuleRevision {
            serial: self
                .revision_head()
                .revision
                .checked_add(1)
                .ok_or("Regelrevision erschöpft.")?,
            effective_tick: tick,
            previous_balance: self.0.rules.balance,
        });
        next_record.0.rules = identity;
        next_record.0.locks.insert(LockReason::CustomRules);
        next_record.validate_revision()?;
        Ok(next_record)
    }
    /// Prospective only. The actual achievement consumer must also check this
    /// active record at event creation, host/guest authority and the E157+
    /// deduplication/baseline. Merely loading a record can never grant awards.
    pub fn prospectively_eligible(&self) -> bool {
        self.0.mode == WorldMode::Campaign
            && self.0.origin == Origin::OfficialCampaign
            && self.0.rules.profile_version == PROFILE_VERSION
            && !self.0.locks.is_locked()
    }
    /// A stable mode-prefixed filename stem. The existing save owner chooses
    /// exact directory/extension (campaign container vs V4) and test_context
    /// containment. No path is derived from display names or player input.
    pub fn slot_stem(&self) -> String {
        format!("{}-{}", self.mode().key(), self.id().hex())
    }

    pub fn encode_snapshot(&self) -> Result<Vec<u8>, String> {
        self.0.validate_shape()?;
        self.validate_revision()?;
        let mut bytes = MAGIC.to_vec();
        bytes.extend(postcard::to_stdvec(&self.0).map_err(|e| e.to_string())?);
        if let Some(revision) = self.1 {
            bytes.extend_from_slice(REVISION_MAGIC);
            bytes.extend(postcard::to_stdvec(&revision).map_err(|e| e.to_string())?);
        }
        if bytes.len() > MAX_MODE_BYTES {
            return Err("Weltmodus-Metadaten zu groß.".into());
        }
        Ok(bytes)
    }
    /// Authoritative save/network writer can validate against the exact
    /// frozen facts again instead of forwarding stale mode metadata.
    pub fn encode_for_snapshot(&self, rules: Rules<'_>, ctx: &Context) -> Result<Vec<u8>, String> {
        Self::restore_snapshot(&self.encode_snapshot()?, rules, ctx)?.encode_snapshot()
    }
    pub fn restore_snapshot(bytes: &[u8], rules: Rules<'_>, ctx: &Context) -> Result<Self, String> {
        if bytes.len() > MAX_MODE_BYTES || !bytes.starts_with(MAGIC) {
            return Err("Unbekannte Weltmodus-Version oder Größe.".into());
        }
        let (mut wire, tail) = postcard::take_from_bytes::<ModeWire>(&bytes[MAGIC.len()..])
            .map_err(|e| format!("Weltmodus: {e}"))?;
        let revision = if tail.is_empty() {
            None
        } else {
            let body = tail
                .strip_prefix(REVISION_MAGIC)
                .ok_or("Überzählige Weltmodus-Daten.")?;
            let (r, rest) = postcard::take_from_bytes::<RuleRevision>(body)
                .map_err(|e| format!("Regelrevision: {e}"))?;
            if !rest.is_empty() {
                return Err("Überzählige Regelrevisionsdaten.".into());
            }
            Some(r)
        };
        // Validate the encoded revision against its encoded mode/locks before
        // local marked-context policy can add any extra sandbox locks.
        Self(wire.clone(), revision).validate_revision()?;
        wire.validate_shape()?;
        let actual = rules.canonical()?;
        let mut identity = actual.identity.clone();
        identity.profile_version = wire.rules.profile_version;
        if wire.rules != identity {
            return Err("Weltmodus-Regelprofil passt nicht zum tatsächlichen Snapshot.".into());
        }
        // Unknown numbers never revive achievements; the already validated
        // underlying world may still be played with the permanent lock.
        if wire.rules.profile_version != PROFILE_VERSION {
            wire.locks.insert(LockReason::UnknownProfile);
        }
        if wire.mode == WorldMode::Campaign && !actual.official()? {
            wire.locks.insert(LockReason::CustomRules);
        }
        if let Some((_, reason)) = test_origin(ctx) {
            wire.mode = WorldMode::Sandbox;
            wire.locks.insert(LockReason::Sandbox);
            wire.locks.insert(reason);
        } else if wire.mode == WorldMode::Sandbox {
            // The real E234 filesystem/network isolation is not optional.
            return Err("Sandbox-Snapshot gehört ausschließlich in markierte Testwelt.".into());
        }
        let mut record = Self::checked(wire)?;
        record.1 = revision;
        record.validate_revision()?;
        Ok(record)
    }
    /// Call on replacement snapshots of the same round. A different world's
    /// initial join uses restore_snapshot, not this exact identity check.
    pub fn restore_rejoin(
        &self,
        bytes: &[u8],
        rules: Rules<'_>,
        ctx: &Context,
    ) -> Result<Self, String> {
        let incoming = Self::restore_snapshot(bytes, rules, ctx)?;
        let old = &self.0;
        let new = &incoming.0;
        if old.id != new.id
            || old.root != new.root
            || old.parent != new.parent
            || old.origin != new.origin
            || old.mode != new.mode
            || old.transition != new.transition
            || !old.rules.same_frozen_world(&new.rules)
            || !new.locks.includes(old.locks)
            || !self.accepts_revision(&incoming)
        {
            return Err(
                "Rejoin darf Welt-ID, Herkunft, Regeln oder Erfolgssperre nicht austauschen."
                    .into(),
            );
        }
        Ok(incoming)
    }
    // For changed heads the network owner additionally compares the actual old
    // and incoming canonical profiles through E159's safe allowlist, and
    // verifies the enclosing accepted volume tick. No standalone caller of
    // restore_rejoin installs a modified balance from an unverified peer.
    fn accepts_revision(&self, incoming: &Self) -> bool {
        let old = self.revision_head();
        let next = incoming.revision_head();
        if old.revision == next.revision {
            return self.0.rules == incoming.0.rules && self.1 == incoming.1;
        }
        if next.revision < old.revision
            || next.effective_tick <= old.effective_tick
            || !matches!(self.mode(), WorldMode::Freeplay | WorldMode::Sandbox)
            || self.prospectively_eligible()
        {
            return false;
        }
        // Adjacent revisions bind exact predecessor. A missed intermediate
        // revision after reconnect may legitimately return to the old values;
        // never mistake that for lower rule authority or a new world.
        incoming.1.is_some_and(|r| {
            old.revision.checked_add(1) != Some(next.revision)
                || r.previous_balance == self.0.rules.balance
        })
    }
    pub fn copy_freeplay(&self, rules: Rules<'_>, ctx: &Context) -> Result<Self, String> {
        self.derive(Transition::Copy, rules, ctx)
    }
    pub fn reset(&self, rules: Rules<'_>, ctx: &Context) -> Result<Self, String> {
        self.derive(Transition::Reset, rules, ctx)
    }
    pub fn prestige(&self, rules: Rules<'_>, ctx: &Context) -> Result<Self, String> {
        self.derive(Transition::Prestige, rules, ctx)
    }
    fn derive(
        &self,
        transition: Transition,
        rules: Rules<'_>,
        ctx: &Context,
    ) -> Result<Self, String> {
        if self.mode() == WorldMode::Sandbox && !ctx.is_isolated() {
            return Err("Sandbox-Welten dürfen nicht in normale Profile abgeleitet werden.".into());
        }
        let actual = rules.canonical()?;
        let official = actual.official()?;
        let mode = if ctx.is_isolated() {
            WorldMode::Sandbox
        } else if transition == Transition::Copy {
            WorldMode::Freeplay
        } else {
            self.mode()
        };
        if mode == WorldMode::Campaign && transition == Transition::Reset && !official {
            return Err("Geänderte Kampagnenregeln nur als getrennte Freeplay-Kopie.".into());
        }
        let mut locks = self.locks();
        locks.union(required_locks(mode, self.origin(), transition));
        if (mode == WorldMode::Campaign && !official) || !actual.uses_stock_rules()? {
            locks.insert(LockReason::CustomRules);
        }
        if transition == Transition::Prestige && !official {
            // No validated official follow-on transition is available at this
            // stage. Preserve playability, fail closed for achievement claims.
            locks.insert(LockReason::UnverifiedPrestige);
        }
        if let Some((_, reason)) = test_origin(ctx) {
            locks.insert(reason);
        }
        Self::checked(ModeWire {
            id: WorldId::new()?,
            root: self.lineage_root(),
            parent: Some(self.id()),
            mode,
            origin: self.origin(),
            transition,
            rules: actual.identity,
            locks,
        })
    }
}

/// Optional bounded metadata outside the frozen replicated registry. Existing
/// V4/CP02/legacy files with no tag retain their exact historical byte layout.
/// This full mode blob uses the existing save/snapshot path, outside the
/// normal persistent registry. E161 has a separately bounded authenticated
/// revision extension of the existing depth delta.
const MODE_WIRE_PREFIX: &str = "__world_mode_";
const MODE_WIRE_KEY: &str = "__world_mode_v1";
pub(crate) fn append_active(
    world: &bevy::prelude::World,
    blobs: &mut Vec<crate::session::types::StateBlob>,
) -> Result<(), String> {
    if blobs.iter().any(|b| b.key.starts_with(MODE_WIRE_PREFIX)) {
        return Err("duplicate world mode metadata".into());
    }
    let Some(record) = world.get_resource::<ModeRecord>() else {
        return Ok(());
    };
    let rules = active_rules(world).ok_or("world mode without actual frozen round")?;
    if let Some(volume) = world
        .get_resource::<crate::planet::ice::IceWorld>()
        .and_then(|i| i.volume())
    {
        record.validate_revision_tick(volume.simulation_tick)?;
    } else if record.revision_head().revision != 0 {
        return Err("Regelrevision ohne echte Volumenrunde.".into());
    }
    let data = record.encode_for_snapshot(rules, crate::test_world::for_world(world))?;
    blobs.push(crate::session::types::StateBlob {
        key: MODE_WIRE_KEY.into(),
        data,
    });
    Ok(())
}
pub(crate) fn active_rules(world: &bevy::prelude::World) -> Option<Rules<'_>> {
    let seed = WorldSeed(world.get_resource::<crate::session::RoundInfo>()?.seed);
    let balancing = world.get_resource::<Balancing>()?;
    let ice = world.get_resource::<crate::planet::ice::IceWorld>()?;
    Some(Rules {
        seed,
        balancing,
        volume: ice.volume().map(|v| &v.profile),
        campaign: world.get_resource::<FrozenCampaignProfile>(),
    })
}
pub(crate) fn mode_blob(
    blobs: &[crate::session::types::StateBlob],
) -> Result<Option<&[u8]>, String> {
    let mut modes = blobs.iter().filter(|b| b.key.starts_with(MODE_WIRE_PREFIX));
    let Some(blob) = modes.next() else {
        return Ok(None);
    };
    if modes.next().is_some() || blob.key != MODE_WIRE_KEY || blob.data.len() > MAX_MODE_BYTES {
        return Err("unsupported or duplicate world mode metadata".into());
    }
    Ok(Some(&blob.data))
}
pub(crate) fn take_mode_blob(
    blobs: &mut Vec<crate::session::types::StateBlob>,
) -> Result<Option<Vec<u8>>, String> {
    let value = mode_blob(blobs)?.map(<[u8]>::to_vec);
    if value.is_some() {
        blobs.retain(|b| b.key != MODE_WIRE_KEY);
    }
    Ok(value)
}
pub(crate) fn validate_mode_blob(
    raw: Option<&[u8]>,
    rules: Rules<'_>,
    ctx: &Context,
) -> Result<Option<ModeRecord>, String> {
    if raw.is_some() && rules.volume.is_none() {
        return Err("explicit world mode requires actual volume profile".into());
    }
    raw.map(|bytes| ModeRecord::restore_snapshot(bytes, rules, ctx))
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::campaign::CampaignBundle,
        save::{depth, format_v4},
        session::RoundInfo,
        test_world::fixture::Fixture,
    };
    fn official() -> (CampaignBundle, FrozenCampaignProfile, WorldProfile) {
        let bundle =
            Balancing::parse_campaign_bundle(include_str!("../../assets/balancing.toml")).unwrap();
        let campaign =
            FrozenCampaignProfile::freeze(bundle.require_campaign().unwrap().clone()).unwrap();
        let volume = bundle
            .strata
            .as_ref()
            .unwrap()
            .freeze(WorldSeed(42), &bundle.values.welt)
            .unwrap();
        (bundle, campaign, volume)
    }
    fn create(rules: Rules<'_>, ctx: &Context, mode: WorldMode) -> ModeRecord {
        let preview = ModePreview::inspect(mode, rules, ctx).unwrap();
        ModeRecord::create(&preview, rules, ctx).unwrap()
    }
    fn raw(wire: &ModeWire) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        bytes.extend(postcard::to_stdvec(wire).unwrap());
        bytes
    }
    #[test]
    fn e156_compiled_official_actual_rules_not_profile_name_or_local_edits() {
        let (bundle, campaign, volume) = official();
        let ctx = Context::default();
        let rules = Rules {
            seed: volume.seed,
            balancing: &bundle.values,
            volume: Some(&volume),
            campaign: Some(&campaign),
        };
        let preview = ModePreview::inspect(WorldMode::Campaign, rules, &ctx).unwrap();
        assert_eq!(preview.gate, CreationGate::Ready);
        assert!(preview.prospectively_eligible());
        let record = ModeRecord::create(&preview, rules, &ctx).unwrap();
        assert!(record.prospectively_eligible());
        assert_eq!(record.rules().seed(), WorldSeed(42));
        assert_eq!(
            record.rules().generator(),
            Some(volume.strata.generator_version)
        );
        assert_eq!(record.rules().profile_version(), PROFILE_VERSION);
        assert_ne!(record.id(), create(rules, &ctx, WorldMode::Campaign).id()); // same seed != identity
        assert!(record.slot_stem().starts_with("campaign-"));
        let mut altered = bundle.values.clone();
        altered.wirtschaft.startgeld += 1.;
        let custom = Rules {
            balancing: &altered,
            ..rules
        };
        let blocked = ModePreview::inspect(WorldMode::Campaign, custom, &ctx).unwrap();
        assert_eq!(blocked.gate, CreationGate::ChooseExplicitFreeplay);
        assert_eq!(blocked.mode, WorldMode::Freeplay);
        assert!(ModeRecord::create(&preview, custom, &ctx).is_err());
        assert!(ModeRecord::create(&blocked, custom, &ctx).is_err());
        let free = create(custom, &ctx, WorldMode::Freeplay);
        assert!(free.locks().contains(LockReason::CustomRules));
        assert!(!free.prospectively_eligible() && free.slot_stem().starts_with("freeplay-"));
        let mut named = campaign.settings().clone();
        named.forschung.thermodynamik.basis_preis += 1.;
        assert_eq!(named.profil_id, campaign.settings().profil_id);
        let fake = FrozenCampaignProfile::freeze(named).unwrap();
        assert_eq!(
            ModePreview::inspect(
                WorldMode::Campaign,
                Rules {
                    campaign: Some(&fake),
                    ..rules
                },
                &ctx
            )
            .unwrap()
            .gate,
            CreationGate::ChooseExplicitFreeplay
        );
        let compact = FrozenCampaignProfile::freeze(
            crate::balancing::campaign::CampaignSettings::parse_fragment(include_str!(
                "../../assets/campaign-profiles/playtest_kompakt.toml"
            ))
            .unwrap(),
        )
        .unwrap();
        assert_eq!(
            ModePreview::inspect(
                WorldMode::Campaign,
                Rules {
                    campaign: Some(&compact),
                    ..rules
                },
                &ctx
            )
            .unwrap()
            .gate,
            CreationGate::ChooseExplicitFreeplay
        );
        assert_eq!(
            ModePreview::inspect(WorldMode::Sandbox, rules, &ctx)
                .unwrap()
                .gate,
            CreationGate::NeedsMarkedSandbox
        );
    }
    #[test]
    fn e156_real_marked_contexts_never_restore_official_eligibility() {
        let (bundle, campaign, volume) = official();
        let rules = Rules {
            seed: volume.seed,
            balancing: &bundle.values,
            volume: Some(&volume),
            campaign: Some(&campaign),
        };
        let ctx = Context::default();
        let normal = create(rules, &ctx, WorldMode::Campaign);
        for (test, origin, reason) in [
            (TestMode::Sandbox, Origin::Sandbox, LockReason::Sandbox),
            (TestMode::Review, Origin::Review, LockReason::Review),
            (TestMode::Demo, Origin::Demo, LockReason::Demo),
        ] {
            let fixture = Fixture::new(test);
            let marked = fixture.context();
            assert!(marked.is_isolated());
            let world = create(rules, &marked, WorldMode::Campaign);
            assert_eq!(world.mode(), WorldMode::Sandbox);
            assert_eq!(world.origin(), origin);
            assert!(world.locks().contains(reason));
            assert!(!world.prospectively_eligible());
            assert!(world.slot_stem().starts_with("sandbox-"));
            let rebadged =
                ModeRecord::restore_snapshot(&normal.encode_snapshot().unwrap(), rules, &marked)
                    .unwrap();
            assert_eq!(rebadged.id(), normal.id());
            assert!(!rebadged.prospectively_eligible());
            assert!(rebadged.locks().contains(reason));
            assert!(
                ModeRecord::restore_snapshot(&world.encode_snapshot().unwrap(), rules, &ctx)
                    .is_err()
            );
            assert!(world.copy_freeplay(rules, &ctx).is_err());
            for derived in [
                world.copy_freeplay(rules, &marked).unwrap(),
                world.reset(rules, &marked).unwrap(),
                world.prestige(rules, &marked).unwrap(),
            ] {
                assert!(derived.locks().includes(world.locks()));
                assert_eq!(derived.parent(), Some(world.id()));
                assert_eq!(derived.lineage_root(), world.lineage_root());
                assert!(!derived.prospectively_eligible());
            }
        }
    }
    #[test]
    fn e156_immutable_golden_v4_migrates_locked_without_changing_original_bytes() {
        // Real historical normal V4 fixture, not a test envelope relabelled as
        // normal and not generated by this test. Never mutate the fixture.
        let bytes = include_bytes!("../../tests/fixtures/e228/golden-v4.eis");
        let header: &[u8; depth::SAVE_HEADER_BYTES] =
            bytes[..depth::SAVE_HEADER_BYTES].try_into().unwrap();
        let envelope = depth::Envelope::parse(header, bytes.len() as u64, &[4]).unwrap();
        let body = &bytes[depth::SAVE_HEADER_BYTES..];
        assert_eq!(depth::checksum(body), envelope.digest);
        let snapshot = format_v4::decode_payload(body).unwrap();
        assert_eq!(format_v4::encode_payload(&snapshot).unwrap(), body);
        let round = snapshot
            .states
            .iter()
            .find(|blob| blob.key == "runde")
            .unwrap();
        let (info, tail) = postcard::take_from_bytes::<RoundInfo>(&round.data).unwrap();
        assert!(tail.is_empty());
        let profile = match &snapshot.world {
            format_v4::SavedWorld::Volume(v) => Some(&v.profile),
            _ => None,
        };
        let rules = Rules {
            seed: WorldSeed(info.seed),
            balancing: &snapshot.balancing,
            volume: profile,
            campaign: None,
        };
        let record =
            ModeRecord::from_legacy(LegacySource::V4Standalone, rules, &Context::default())
                .unwrap();
        assert_eq!(record.rules().seed(), WorldSeed(77));
        assert_eq!(record.mode(), WorldMode::Freeplay);
        assert!(record.locks().contains(LockReason::LegacyOrigin));
        assert!(!record.prospectively_eligible());
        let migrated = record.encode_snapshot().unwrap();
        assert_eq!(
            ModeRecord::restore_snapshot(&migrated, rules, &Context::default()).unwrap(),
            record
        );
        assert_eq!(format_v4::encode_payload(&snapshot).unwrap(), body);
    }
    #[test]
    fn e156_copy_reset_prestige_rejoin_and_unknown_provenance_never_drop_locks() {
        let (bundle, campaign, volume) = official();
        let ctx = Context::default();
        let rules = Rules {
            seed: volume.seed,
            balancing: &bundle.values,
            volume: Some(&volume),
            campaign: Some(&campaign),
        };
        let normal = create(rules, &ctx, WorldMode::Campaign);
        for source in [
            LegacySource::Unknown,
            LegacySource::CampaignArchiveWithoutMode,
        ] {
            let old = ModeRecord::from_legacy(source, rules, &ctx).unwrap();
            assert!(!old.prospectively_eligible());
            for derived in [
                old.copy_freeplay(rules, &ctx).unwrap(),
                old.reset(rules, &ctx).unwrap(),
                old.prestige(rules, &ctx).unwrap(),
            ] {
                assert!(derived.locks().includes(old.locks()));
                assert_eq!(derived.mode(), WorldMode::Freeplay);
                assert_ne!(derived.id(), old.id());
                assert_ne!(derived.slot_stem(), old.slot_stem());
                assert!(!derived.prospectively_eligible());
            }
        }
        let copy = normal.copy_freeplay(rules, &ctx).unwrap();
        assert!(copy.locks().contains(LockReason::Copy));
        let reset = copy.reset(rules, &ctx).unwrap();
        let prestige = reset.prestige(rules, &ctx).unwrap();
        assert!(prestige.locks().contains(LockReason::Copy));
        assert_eq!(prestige.lineage_root(), normal.id());
        let bytes = prestige.encode_snapshot().unwrap();
        assert_eq!(
            prestige.restore_rejoin(&bytes, rules, &ctx).unwrap(),
            prestige
        );
        let mut stripped = prestige.0.clone();
        stripped.locks.0 &= !LockReason::Copy.bit();
        assert!(
            prestige
                .restore_rejoin(&raw(&stripped), rules, &ctx)
                .is_err()
        );
        assert!(
            prestige
                .restore_rejoin(&normal.encode_snapshot().unwrap(), rules, &ctx)
                .is_err()
        );
        let mut forged = copy.0.clone();
        forged.locks = Locks::default();
        assert!(ModeRecord::restore_snapshot(&raw(&forged), rules, &ctx).is_err());
        let mut unknown_version = normal.0.clone();
        unknown_version.rules.profile_version = 999;
        let old = ModeRecord::restore_snapshot(&raw(&unknown_version), rules, &ctx).unwrap();
        assert!(old.locks().contains(LockReason::UnknownProfile));
        assert!(!old.reset(rules, &ctx).unwrap().prospectively_eligible());
    }
    #[test]
    fn e156_typed_snapshot_actual_profile_mismatch_and_graphics_language_independence() {
        let (bundle, campaign, volume) = official();
        let rules = Rules {
            seed: volume.seed,
            balancing: &bundle.values,
            volume: Some(&volume),
            campaign: Some(&campaign),
        };
        let ctx = Context::default();
        let mut world = bevy::prelude::World::new();
        world.insert_resource(ctx.clone());
        world.insert_resource(crate::preferences::Preferences::default());
        let before = ModePreview::inspect(
            WorldMode::Campaign,
            rules,
            crate::test_world::for_world(&world),
        )
        .unwrap();
        let record =
            ModeRecord::create(&before, rules, crate::test_world::for_world(&world)).unwrap();
        let bytes = record.encode_snapshot().unwrap();
        {
            let mut prefs = world.resource_mut::<crate::preferences::Preferences>();
            prefs.language = crate::preferences::LocalLanguage::En;
            prefs.graphics = crate::studio::display::Graphics::profile(
                crate::studio::display::Profile::Performance,
            )
            .unwrap();
            prefs.master = 0.1;
        }
        assert_eq!(
            ModePreview::inspect(
                WorldMode::Campaign,
                rules,
                crate::test_world::for_world(&world)
            )
            .unwrap(),
            before
        );
        assert_eq!(
            ModeRecord::restore_snapshot(&bytes, rules, crate::test_world::for_world(&world))
                .unwrap(),
            record
        );
        let mut altered = bundle.values.clone();
        altered.wirtschaft.startgeld += 5.;
        assert!(
            ModeRecord::restore_snapshot(
                &bytes,
                Rules {
                    balancing: &altered,
                    ..rules
                },
                &ctx
            )
            .is_err()
        );
        assert!(
            ModeRecord::restore_snapshot(
                &bytes,
                Rules {
                    seed: WorldSeed(43),
                    ..rules
                },
                &ctx
            )
            .is_err()
        );
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(ModeRecord::restore_snapshot(&trailing, rules, &ctx).is_err());
        assert!(ModeRecord::restore_snapshot(&bytes[..bytes.len() - 1], rules, &ctx).is_err());
        let mut invalid = record.0.clone();
        invalid.id = WorldId([0; 16]);
        assert!(ModeRecord::restore_snapshot(&raw(&invalid), rules, &ctx).is_err());
    }
}
