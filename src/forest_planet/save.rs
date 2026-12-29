//! E249 CPU save foundation for ForestSurfaceV1, independent of legacy Volume.
//!
//! This codec persists validated world identity, the authoritative FrostSurface
//! snapshot, and already-paid economic/progression state. Decoding creates no
//! heat offers or payouts. Actual host integration and native rejoin are later
//! gates; no normal game save path is registered or migrated by this module.
use super::{
    terrain::{FOREST_TERRAIN_VERSION, ForestTerrainSettings},
    thaw::{FrostSnapshot, FrostSurface, FrostTileState},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

pub const FOREST_SAVE_MAGIC: [u8; 8] = *b"FORESTV1";
pub const FOREST_SAVE_SCHEMA: u16 = 1;
pub const FOREST_LAYOUT_VERSION: u32 = 1;
pub const FOREST_PROGRESSION_SCHEMA: u16 = 1;
pub const FOREST_TOOL_CATALOG_VERSION: u16 = 1;
const CONFIGURED_TOOL_CATALOG_VERSION: u16=2;
// Nested only inside explicitly selected extended checkpoints. Same scalar
// frost/wallet layout; separate magic/schema rejects standalone old readers.
const CONFIGURED_SAVE_MAGIC:[u8;8]=*b"FORESTV2";
const CONFIGURED_SAVE_SCHEMA:u16=2;
const HEADER_LEN: usize = 8 + 2 + 8 + 8;
/// Explicit CPU-preview bounds, not a claim that the final whole-world save
/// fits this envelope. Revisit with bounded streaming before raising limits.
pub const MAX_SAVE_PAYLOAD_BYTES: usize = 64 * 1024 * 1024;
const MAX_STORED_TILES: usize = 1_000_000;
const MAX_PROGRESS_REGIONS: usize = 100_000;
const MAX_PROGRESS_RECEIPTS: usize = MAX_PROGRESS_REGIONS + 1;
// Original direct-only vocabulary; its public V1 byte contract is retained.
const TOOL_IDS: &[&str] = &[
    "atem",
    "feuerstock",
    "feuerzeug",
    "sturmfeuerzeug",
    "bunsenbrenner",
    "unkrautbrenner",
    "doppel_unkrautbrenner",
    "flammenwerfer",
    "grosser_flammenwerfer",
    "lava_gun",
];
const CONFIGURED_TOOL_IDS:&[&str]=&["lavawerfer","plasmapistole","plasmagewehr","plasmawerfer"];
/// Explicit selected inner wallet catalogue. Configured worlds which still
/// own only direct equipment retain valid historical V1 bytes; the first
/// actually owned configured tool selects V2. No implicit old-world upgrade.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum ForestWalletCatalog{DirectV1,ConfiguredV2}
impl ForestWalletCatalog{
    pub(crate) fn for_owned_tools(owned:&[String],configured_enabled:bool)->Result<Self,String>{
        let configured=owned.iter().any(|id|CONFIGURED_TOOL_IDS.contains(&id.as_str()));
        if configured&&!configured_enabled{return Err("configured owned tool in direct-only Forest authority".into());}
        Ok(if configured{Self::ConfiguredV2}else{Self::DirectV1})
    }
    pub(crate) fn validate_wallet(wallet:&ForestWallet,configured_enabled:bool)->Result<Self,String>{
        let catalog=Self::for_owned_tools(&wallet.owned_tools,configured_enabled)?;
        if wallet.tool_catalog_version!=catalog.version()||catalog==Self::ConfiguredV2&&wallet.sandbox{
            return Err("Forest wallet catalogue differs from actual configured ownership/authority".into());
        }
        Ok(catalog)
    }
    pub(crate) fn version(self)->u16{match self{Self::DirectV1=>FOREST_TOOL_CATALOG_VERSION,Self::ConfiguredV2=>CONFIGURED_TOOL_CATALOG_VERSION}}
    fn magic(self)->[u8;8]{match self{Self::DirectV1=>FOREST_SAVE_MAGIC,Self::ConfiguredV2=>CONFIGURED_SAVE_MAGIC}}
    fn schema(self)->u16{match self{Self::DirectV1=>FOREST_SAVE_SCHEMA,Self::ConfiguredV2=>CONFIGURED_SAVE_SCHEMA}}
    fn contains(self,id:&str)->bool{TOOL_IDS.contains(&id)||self==Self::ConfiguredV2&&CONFIGURED_TOOL_IDS.contains(&id)}
    fn max_tools(self)->usize{TOOL_IDS.len()+if self==Self::ConfiguredV2{CONFIGURED_TOOL_IDS.len()}else{0}}
}

/// Stable wire values, intentionally separate from the live terrain struct (it
/// does not derive Serialize). No defaults are substituted during loading.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrozenTerrainSettings {
    pub mean_elevation_m: f64,
    pub broad_wavelength_m: f64,
    pub broad_amplitude_m: f64,
    pub hill_wavelength_m: f64,
    pub hill_amplitude_m: f64,
    pub detail_wavelength_m: f64,
    pub detail_amplitude_m: f64,
    pub moisture_wavelength_m: f64,
    pub lake_level_m: f64,
    pub wetland_height_m: f64,
    pub wetland_min_moisture: f64,
    pub normal_probe_step_m: f64,
}
impl From<ForestTerrainSettings> for FrozenTerrainSettings {
    fn from(v: ForestTerrainSettings) -> Self {
        Self {
            mean_elevation_m: v.mean_elevation_m,
            broad_wavelength_m: v.broad_wavelength_m,
            broad_amplitude_m: v.broad_amplitude_m,
            hill_wavelength_m: v.hill_wavelength_m,
            hill_amplitude_m: v.hill_amplitude_m,
            detail_wavelength_m: v.detail_wavelength_m,
            detail_amplitude_m: v.detail_amplitude_m,
            moisture_wavelength_m: v.moisture_wavelength_m,
            lake_level_m: v.lake_level_m,
            wetland_height_m: v.wetland_height_m,
            wetland_min_moisture: v.wetland_min_moisture,
            normal_probe_step_m: v.normal_probe_step_m,
        }
    }
}
impl From<FrozenTerrainSettings> for ForestTerrainSettings {
    fn from(v: FrozenTerrainSettings) -> Self {
        Self {
            mean_elevation_m: v.mean_elevation_m,
            broad_wavelength_m: v.broad_wavelength_m,
            broad_amplitude_m: v.broad_amplitude_m,
            hill_wavelength_m: v.hill_wavelength_m,
            hill_amplitude_m: v.hill_amplitude_m,
            detail_wavelength_m: v.detail_wavelength_m,
            detail_amplitude_m: v.detail_amplitude_m,
            moisture_wavelength_m: v.moisture_wavelength_m,
            lake_level_m: v.lake_level_m,
            wetland_height_m: v.wetland_height_m,
            wetland_min_moisture: v.wetland_min_moisture,
            normal_probe_step_m: v.normal_probe_step_m,
        }
    }
}

/// Recipe identity for the first bounded authored/seeded layout. Digest is
/// supplied by the actual layout owner (e.g. hash of frozen recipe/settings),
/// not inferred anew from a mutable install. Compare against the expected
/// profile before constructing a play session. A whole-globe layout requires
/// a new version/profile rather than silently reinterpreting these fields.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrozenLayoutSettings {
    pub version: u32,
    pub layout_seed: u64,
    pub recipe_digest: [u8; 32],
    pub origin_direction: [f64; 3],
    pub patch_half_extent_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForestWorldIdentity {
    pub seed: u64,
    pub radius_m: f64,
    pub terrain_version: u32,
    pub terrain: FrozenTerrainSettings,
    pub layout: FrozenLayoutSettings,
    pub nominal_frost_thickness_m: f64,
}
impl ForestWorldIdentity {
    pub fn validate(&self) -> Result<(), String> {
        if self.terrain_version != FOREST_TERRAIN_VERSION {
            return Err(format!(
                "unsupported Forest terrain version {}",
                self.terrain_version
            ));
        }
        if !self.radius_m.is_finite()
            || self.radius_m <= 0.0
            || !(4.0 * std::f64::consts::PI * self.radius_m * self.radius_m).is_finite()
            || self.radius_m * self.radius_m <= 0.0
        {
            return Err("invalid Forest reference radius".into());
        }
        ForestTerrainSettings::from(self.terrain)
            .validate(self.radius_m)
            .map_err(|key| format!("invalid frozen terrain setting: {key}"))?;
        let layout = &self.layout;
        if layout.version != FOREST_LAYOUT_VERSION {
            return Err(format!(
                "unsupported Forest layout version {}",
                layout.version
            ));
        }
        if layout.recipe_digest == [0; 32] {
            return Err("missing layout recipe identity".into());
        }
        let norm2 = layout.origin_direction.iter().map(|x| x * x).sum::<f64>();
        if !layout.origin_direction.iter().all(|x| x.is_finite()) || (norm2 - 1.0).abs() > 1e-8 {
            return Err("layout origin must be a finite unit direction".into());
        }
        // Bounded tangent patch, not a second sphere or terrain setting.
        if !layout.patch_half_extent_m.is_finite()
            || layout.patch_half_extent_m <= 0.0
            || layout.patch_half_extent_m > self.radius_m * 0.25
        {
            return Err("layout patch half extent out of Forest V1 bounds".into());
        }
        if !self.nominal_frost_thickness_m.is_finite()
            || self.nominal_frost_thickness_m <= 0.0
            || self.nominal_frost_thickness_m > 1.0
            || self.nominal_frost_thickness_m > self.radius_m * 0.01
        {
            return Err("invalid uniform thin frost thickness".into());
        }
        Ok(())
    }
}

/// Already-paid wallet record. Ownership uses names, never UI indexes. The
/// saved balance is cross-checked from the saved accounting terms; loading
/// must restore these values directly rather than replay `record_area` or
/// buying each owned tool again. No sandbox infinity is serialized.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForestWallet {
    pub tool_catalog_version: u16,
    pub sandbox: bool,
    pub starting_balance: f64,
    pub spent: f64,
    pub money_per_m2: f64,
    pub paid_area_m2: f64,
    pub balance: f64,
    /// Strict lexicographic order, unique stable IDs.
    pub owned_tools: Vec<String>,
    pub selected_tool: String,
}
impl ForestWallet {
    pub fn canonicalize_ownership_order(&mut self) {
        // Sort, but deliberately do not erase duplicate purchases silently.
        self.owned_tools.sort();
    }
    pub(crate) fn validate_catalog(&self, thawed:f64, bonus:f64,catalog:ForestWalletCatalog) -> Result<(),String>{
        if ForestWalletCatalog::validate_wallet(self,catalog==ForestWalletCatalog::ConfiguredV2)?!=catalog{
            return Err("unsupported Forest tool catalog version".into());
        }
        for (name, value) in [
            ("starting_balance", self.starting_balance),
            ("spent", self.spent),
            ("money_per_m2", self.money_per_m2),
            ("paid_area_m2", self.paid_area_m2),
            ("balance", self.balance),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(format!("invalid wallet {name}"));
            }
        }
        if self.money_per_m2 <= 0.0 {
            return Err("wallet money_per_m2 must be positive".into());
        }
        if self.sandbox && self.spent != 0.0 {
            return Err("sandbox purchases cannot debit the wallet".into());
        }
        if self.owned_tools.len() > catalog.max_tools()
            || self.owned_tools.windows(2).any(|p| p[0] >= p[1])
            || self
                .owned_tools
                .iter()
                .any(|id| !catalog.contains(id.as_str()))
        {
            return Err("invalid, duplicate or unsorted Forest tool ownership".into());
        }
        if !self.owned_tools.iter().any(|id| id == "atem") {
            return Err("Forest starting tool Atem is not owned".into());
        }
        if !self.owned_tools.iter().any(|id| id == &self.selected_tool) {
            return Err("selected Forest tool is not owned".into());
        }
        // Absolute floor covers tiny partial-cell roundoff; relative tolerance
        // is much smaller than a single 0.01m² breath even at R=2000 full area.
        let area_tol = (thawed.abs() * 2e-12).clamp(1e-10, 1e-4);
        if self.paid_area_m2 > thawed + area_tol {
            return Err("wallet paid area exceeds authoritative thaw".into());
        }
        let gross = self.starting_balance + self.paid_area_m2 * self.money_per_m2 + bonus;
        if !gross.is_finite() {
            return Err("wallet accounting overflow".into());
        }
        let tol = (gross.abs() * 64.0 * f64::EPSILON).max(1e-10);
        if self.spent > gross + tol || (self.balance - (gross - self.spent).max(0.0)).abs() > tol {
            return Err("wallet balance does not match paid area, spending and receipts".into());
        }
        Ok(())
    }
}

/// Optional E248 handoff. Region IDs and receipt sequence numbers are stable
/// authority-issued IDs, not camera order, and all entries are already paid.
/// `region_id=None` reserves the unique world-finale receipt. No new bonus is
/// awarded by this save codec; E248 determines when a receipt is issued.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForestProgressReceipt {
    pub sequence: u64,
    pub region_id: Option<u64>,
    pub awarded: f64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForestProgression {
    pub schema: u16,
    /// Strictly sorted, unique nonzero IDs of completed regions.
    pub completed_regions: Vec<u64>,
    /// Strictly increasing, nonzero sequence, at most one bonus per region
    /// and one global finale. Never replay on reload/rejoin.
    pub receipts: Vec<ForestProgressReceipt>,
}
impl ForestProgression {
    fn validate(&self) -> Result<f64, String> {
        if self.schema != FOREST_PROGRESSION_SCHEMA {
            return Err("unsupported Forest progression schema".into());
        }
        if self.completed_regions.len() > MAX_PROGRESS_REGIONS
            || self.receipts.len() > MAX_PROGRESS_RECEIPTS
            || self.completed_regions.contains(&0)
            || self.completed_regions.windows(2).any(|p| p[0] >= p[1])
            || self.receipts.iter().any(|r| r.sequence == 0)
            || self
                .receipts
                .windows(2)
                .any(|p| p[0].sequence >= p[1].sequence)
        {
            return Err("invalid, duplicate or unsorted progression IDs".into());
        }
        let mut regions = BTreeSet::new();
        let mut bonus = 0.0;
        for receipt in &self.receipts {
            if !receipt.awarded.is_finite() || receipt.awarded < 0.0 {
                return Err("invalid progression award".into());
            }
            if let Some(id) = receipt.region_id {
                if self.completed_regions.binary_search(&id).is_err() {
                    return Err("receipt references incomplete/unknown region".into());
                }
            } else if self.completed_regions.is_empty() {
                return Err("world finale receipt without completed regions".into());
            }
            if !regions.insert(receipt.region_id) {
                return Err("duplicate region/finale receipt".into());
            }
            bonus += receipt.awarded;
            if !bonus.is_finite() {
                return Err("progression award overflow".into());
            }
        }
        Ok(bonus)
    }
}

/// The envelope schema is held in the fixed binary header. `FrostSnapshot`
/// retains its independent coarse v1 / fine v2 schema with no migration.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ForestSave {
    pub world: ForestWorldIdentity,
    pub frost: FrostSnapshot,
    pub wallet: ForestWallet,
    pub progression: Option<ForestProgression>,
}
impl ForestSave {
    pub fn capture(
        world: ForestWorldIdentity,
        frost: &FrostSurface,
        wallet: ForestWallet,
        progression: Option<ForestProgression>,
    ) -> Result<Self, String> {
        Self::capture_for_catalog(world,frost,wallet,progression,ForestWalletCatalog::DirectV1)
    }
    pub(crate) fn capture_for_catalog(world:ForestWorldIdentity,frost:&FrostSurface,wallet:ForestWallet,
        progression:Option<ForestProgression>,catalog:ForestWalletCatalog)->Result<Self,String>{
        let save=Self{world,frost:frost.try_legacy_snapshot()?,wallet,progression};
        save.validate_for_catalog(catalog)?;Ok(save)
    }
    /// Public historical codec never admits configured ownership. Extended
    /// actual frozen profile binds the exact specific catalogue explicitly.
    pub fn validate(&self)->Result<(),String>{self.validate_for_catalog(ForestWalletCatalog::DirectV1)}
    pub(crate) fn validate_for_catalog(&self,catalog:ForestWalletCatalog)->Result<(),String>{
        self.world.validate()?;
        if self.frost.radius_m.to_bits() != self.world.radius_m.to_bits() {
            return Err("foreign FrostSnapshot radius".into());
        }
        if self.frost.tiles.len() > MAX_STORED_TILES {
            return Err("too many frost tiles for bounded Forest save".into());
        }
        // Bound the conservative maximum postcard size before cloning or
        // allocating an encoded Vec. Varint field overhead is overestimated;
        // callers near this preview ceiling must use a later streaming schema.
        let progress_bytes = self.progression.as_ref().map_or(0, |p| {
            p.completed_regions
                .len()
                .saturating_mul(10)
                .saturating_add(p.receipts.len().saturating_mul(48))
        });
        let estimated_bytes =
            self.frost
                .tiles
                .iter()
                .fold(4096usize.saturating_add(progress_bytes), |sum, t| {
                    let data = match &t.state {
                        FrostTileState::Clear => 0,
                        FrostTileState::Mixed(v) => v.len(),
                    };
                    sum.saturating_add(24).saturating_add(data)
                });
        if estimated_bytes > MAX_SAVE_PAYLOAD_BYTES {
            return Err("Forest snapshot exceeds conservative bounded codec size".into());
        }
        let frost = FrostSurface::from_snapshot(self.frost.clone())?;
        let thawed = frost.thawed_area_m2();
        if !thawed.is_finite()
            || thawed < 0.0
            || thawed > frost.total_area_m2() + (frost.total_area_m2() * 2e-12).max(1e-10)
        {
            return Err("invalid authoritative frost area".into());
        }
        let bonus = self
            .progression
            .as_ref()
            .map(ForestProgression::validate)
            .transpose()?
            .unwrap_or(0.0);
        self.wallet.validate_catalog(thawed,bonus,catalog)
    }
    pub fn validate_for_world(&self,expected:&ForestWorldIdentity)->Result<(),String>{
        self.validate_for_world_catalog(expected,ForestWalletCatalog::DirectV1)
    }
    pub(crate) fn validate_for_world_catalog(&self,expected:&ForestWorldIdentity,catalog:ForestWalletCatalog)->Result<(),String>{
        self.validate_for_catalog(catalog)?;
        expected.validate()?;
        if &self.world != expected {
            return Err("foreign Forest world seed/radius/frozen terrain/layout identity".into());
        }
        Ok(())
    }
    /// Return the exact sparse frost state without producing any delta or
    /// touching wallet/progression balances. Caller restores wallet directly.
    pub fn restore_frost(&self)->Result<FrostSurface,String>{self.restore_frost_for_catalog(ForestWalletCatalog::DirectV1)}
    pub(crate) fn restore_frost_for_catalog(&self,catalog:ForestWalletCatalog)->Result<FrostSurface,String>{
        self.validate_for_catalog(catalog)?;FrostSurface::from_snapshot(self.frost.clone())
    }
}

// Deliberate non-cryptographic corruption check. This validates transport and
// disk damage, not untrusted multiplayer authentication or anti-cheat.
fn checksum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}
fn frame(payload:&[u8])->Result<Vec<u8>,String>{frame_for_catalog(payload,ForestWalletCatalog::DirectV1)}
fn frame_for_catalog(payload:&[u8],catalog:ForestWalletCatalog)->Result<Vec<u8>,String>{
    if payload.len() > MAX_SAVE_PAYLOAD_BYTES {
        return Err("Forest save payload exceeds bounded codec limit".into());
    }
    let mut output = Vec::with_capacity(HEADER_LEN + payload.len());
    output.extend(catalog.magic());
    output.extend(catalog.schema().to_le_bytes());
    output.extend((payload.len() as u64).to_le_bytes());
    output.extend(checksum(payload).to_le_bytes());
    output.extend(payload);
    Ok(output)
}
pub fn encode(save:&ForestSave)->Result<Vec<u8>,String>{
    save.validate()?;let payload=postcard::to_stdvec(save).map_err(|e|format!("Forest save encoding: {e}"))?;frame(&payload)
}
pub(crate) fn encode_for_catalog(save:&ForestSave,catalog:ForestWalletCatalog)->Result<Vec<u8>,String>{
    save.validate_for_catalog(catalog)?;
    let payload=postcard::to_stdvec(save).map_err(|e|format!("Forest save encoding: {e}"))?;
    frame_for_catalog(&payload,catalog)
}
pub fn decode(bytes:&[u8])->Result<ForestSave,String>{decode_for_catalog(bytes,ForestWalletCatalog::DirectV1)}
/// Internal structural nested extended parser only. Actual selected profile
/// must still validate declared ownership and configured capability against
/// its real economy before this can become a save/restore acceptance.
pub(crate) fn decode_extended_catalog(bytes:&[u8])->Result<ForestSave,String>{
    let catalog=if bytes.get(..8)==Some(CONFIGURED_SAVE_MAGIC.as_slice()){ForestWalletCatalog::ConfiguredV2}else{ForestWalletCatalog::DirectV1};
    decode_for_catalog(bytes,catalog)
}
fn decode_for_catalog(bytes:&[u8],catalog:ForestWalletCatalog)->Result<ForestSave,String>{
    if bytes.len() < HEADER_LEN {
        return Err("truncated Forest save header".into());
    }
    if bytes[..8] != catalog.magic() {
        return Err("not a ForestSurfaceV1 save (legacy/foreign format untouched)".into());
    }
    let version = u16::from_le_bytes(bytes[8..10].try_into().unwrap());
    if version != catalog.schema() {
        return Err(format!("unsupported Forest save schema {version}"));
    }
    let length = u64::from_le_bytes(bytes[10..18].try_into().unwrap());
    if length > MAX_SAVE_PAYLOAD_BYTES as u64 || length != (bytes.len() - HEADER_LEN) as u64 {
        return Err("Forest save payload length mismatch or limit exceeded".into());
    }
    let expected = u64::from_le_bytes(bytes[18..26].try_into().unwrap());
    let payload = &bytes[HEADER_LEN..];
    if checksum(payload) != expected {
        return Err("Forest save corruption checksum mismatch".into());
    }
    let (save, rest) = postcard::take_from_bytes::<ForestSave>(payload)
        .map_err(|e| format!("Forest save decoding: {e}"))?;
    if !rest.is_empty() {
        return Err("trailing bytes in Forest save payload".into());
    }
    save.validate_for_catalog(catalog)?;
    Ok(save)
}
pub fn decode_for_world(
    bytes: &[u8],
    expected: &ForestWorldIdentity,
) -> Result<ForestSave, String> {
    let save = decode(bytes)?;
    save.validate_for_world(expected)?;
    Ok(save)
}
pub fn read_save(path: &Path) -> Result<ForestSave, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take((HEADER_LEN + MAX_SAVE_PAYLOAD_BYTES + 1) as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    decode(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

static TEMP_NONCE: AtomicU64 = AtomicU64::new(0);
struct OwnedTemp(PathBuf);
impl Drop for OwnedTemp {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
fn create_temp(parent: &Path) -> Result<(OwnedTemp, File), io::Error> {
    for _ in 0..32 {
        let nonce = TEMP_NONCE.fetch_add(1, Ordering::Relaxed);
        let ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let path = parent.join(format!(".forest-{}-{ns}-{nonce}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((OwnedTemp(path), file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "could not reserve unique Forest temp file",
    ))
}

/// Atomic host/single-writer helper. Write and sync a unique file alongside the
/// target, then publish. New saves use a no-clobber hard link: if another file
/// appears concurrently, the operation fails rather than overwrites it.
/// Existing destinations MUST be normal, valid Forest files for the exact
/// same frozen world and sandbox role; legacy/corrupt/other-world files are
/// left intact. Replacement uses the OS atomic rename, never remove-then-move.
/// Concurrent noncooperating external writers are outside this single-host
/// contract; callers must serialize same-destination commits.
pub fn write_atomic(path: &Path, save: &ForestSave) -> Result<(), String> {
    let bytes = encode(save)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if path.file_name().is_none() {
        return Err("Forest save needs an explicit file name".into());
    }
    let existing = match fs::symlink_metadata(path) {
        Ok(meta) => {
            if !meta.file_type().is_file() || meta.file_type().is_symlink() {
                return Err("refusing to replace non-regular Forest destination".into());
            }
            let old = read_save(path)?;
            old.validate_for_world(&save.world)?;
            if old.wallet.sandbox != save.wallet.sandbox {
                return Err("refusing to overwrite sandbox/normal Forest save across modes".into());
            }
            Some(old)
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("{}: {e}", path.display())),
    };
    let (temp, mut file) =
        create_temp(parent).map_err(|e| format!("reserve Forest temp file: {e}"))?;
    file.write_all(&bytes)
        .and_then(|_| file.sync_all())
        .map_err(|e| format!("write/sync Forest temp file: {e}"))?;
    drop(file);
    if let Some(old) = existing {
        // Fail closed if a file changed while the new image was being synced.
        // This narrows the externally racing writer window; same-destination
        // writes still require the documented single-host serialization.
        let now =
            fs::symlink_metadata(path).map_err(|e| format!("Forest destination changed: {e}"))?;
        if !now.file_type().is_file() || now.file_type().is_symlink() || read_save(path)? != old {
            return Err("Forest destination changed during atomic write".into());
        }
        fs::rename(&temp.0, path).map_err(|e| {
            format!("atomic Forest save replacement (previous file retained on failure): {e}")
        })?;
    } else {
        fs::hard_link(&temp.0, path)
            .map_err(|e| format!("publish new Forest save without clobber: {e}"))?;
    }
    drop(temp); // unlink the unique temp name only; published file stays
    #[cfg(unix)]
    File::open(parent)
        .and_then(|d| d.sync_all())
        .map_err(|e| format!("Forest save published but directory sync failed: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::thaw::{FINE_FACE_RESOLUTION, FINE_FROST_VERSION, FROST_VERSION};
    use super::*;
    use bevy::math::DVec3;
    use std::f64::consts::PI;

    fn world() -> ForestWorldIdentity {
        ForestWorldIdentity {
            seed: 42,
            radius_m: 2000.0,
            terrain_version: FOREST_TERRAIN_VERSION,
            terrain: ForestTerrainSettings::default().into(),
            layout: FrozenLayoutSettings {
                version: FOREST_LAYOUT_VERSION,
                layout_seed: 42,
                recipe_digest: [0xa5; 32],
                origin_direction: [0.0, 1.0, 0.0],
                patch_half_extent_m: 140.0,
            },
            nominal_frost_thickness_m: 0.15,
        }
    }
    fn wallet(area: f64) -> ForestWallet {
        ForestWallet {
            tool_catalog_version: FOREST_TOOL_CATALOG_VERSION,
            sandbox: false,
            starting_balance: 0.01,
            spent: 0.01,
            money_per_m2: 1.0,
            paid_area_m2: area,
            balance: area,
            owned_tools: vec!["atem".into()],
            selected_tool: "atem".into(),
        }
    }
    fn fine() -> ForestSave {
        let mut f = FrostSurface::new(2000.0, FINE_FACE_RESOLUTION).unwrap();
        let r = (0.01 / PI).sqrt();
        let p = DVec3::new(1.0, 1.0, 0.0).normalize();
        let q = (p + DVec3::Z * (0.035 / 2000.0)).normalize();
        let a = f.apply_budgeted_disc(p, r, 0.01).unwrap().newly_thawed_m2;
        let b = f.apply_budgeted_disc(q, r, 0.01).unwrap().newly_thawed_m2;
        assert!((0.0099..=0.01).contains(&a));
        assert!(b > 0.0 && b < a);
        ForestSave::capture(world(), &f, wallet(a + b), None).unwrap()
    }
    #[test]
    fn configured_inner_wallet_catalogue_is_explicit_and_preserves_direct_bytes() {
        let old=fine();let bytes=encode(&old).unwrap();
        assert_eq!(ForestWalletCatalog::validate_wallet(&old.wallet,true).unwrap(),ForestWalletCatalog::DirectV1);
        assert_eq!(encode_for_catalog(&old,ForestWalletCatalog::DirectV1).unwrap(),bytes);
        assert_eq!(decode_extended_catalog(&bytes).unwrap(),old);
        // Structural codec fixtures only. Actual ownership costs and purchase
        // receipts are separately verified by the real frozen economy owner.
        for id in CONFIGURED_TOOL_IDS {
            let mut configured=old.clone();configured.wallet.owned_tools.push((*id).into());
            configured.wallet.selected_tool=(*id).into();configured.wallet.canonicalize_ownership_order();
            assert!(ForestWalletCatalog::validate_wallet(&configured.wallet,true).is_err()); // old declared V1 cannot contain it
            configured.wallet.tool_catalog_version=CONFIGURED_TOOL_CATALOG_VERSION;
            assert_eq!(ForestWalletCatalog::validate_wallet(&configured.wallet,true).unwrap(),ForestWalletCatalog::ConfiguredV2);
            assert!(ForestWalletCatalog::validate_wallet(&configured.wallet,false).is_err());
            assert!(configured.validate().is_err());assert!(encode(&configured).is_err());
            let extended=encode_for_catalog(&configured,ForestWalletCatalog::ConfiguredV2).unwrap();
            assert_eq!(&extended[..8],&CONFIGURED_SAVE_MAGIC);
            assert!(decode(&extended).is_err());
            assert_eq!(decode_extended_catalog(&extended).unwrap(),configured);
        }
        let mut wrong=old.clone();wrong.wallet.tool_catalog_version=CONFIGURED_TOOL_CATALOG_VERSION;
        assert!(encode_for_catalog(&wrong,ForestWalletCatalog::ConfiguredV2).is_err()); // no fabricated upgrade before actual ownership
    }
    #[test]
    fn fine_roundtrip_preserves_authority_and_paid_ledger() {
        let before = fine();
        assert_eq!(before.frost.version, FINE_FROST_VERSION);
        let bytes = encode(&before).unwrap();
        let decoded = decode_for_world(&bytes, &before.world).unwrap();
        assert_eq!(decoded, before);
        assert_eq!(encode(&decoded).unwrap(), bytes);
        let mut f = decoded.restore_frost().unwrap();
        assert_eq!(f.snapshot(), before.frost);
        let p = DVec3::new(1.0, 1.0, 0.0).normalize();
        let q = (p + DVec3::Z * (0.035 / 2000.0)).normalize();
        assert_eq!(
            f.apply_budgeted_disc(q, (0.01 / PI).sqrt(), 0.01)
                .unwrap()
                .newly_thawed_m2,
            0.0
        );
        assert_eq!(f.snapshot(), before.frost);
        assert_eq!(
            decoded.wallet.paid_area_m2.to_bits(),
            before.wallet.paid_area_m2.to_bits()
        );
        assert_eq!(
            decoded.wallet.balance.to_bits(),
            before.wallet.balance.to_bits()
        );
        assert_eq!(
            ForestTerrainSettings::from(decoded.world.terrain),
            ForestTerrainSettings::default()
        );
        println!(
            "FOREST_SAVE_FINE_V2 bytes={} paid_m2={:.9} duplicate_after_reload=0",
            bytes.len(),
            decoded.wallet.paid_area_m2
        );
    }
    #[test]
    fn coarse_v1_remains_coarse_without_migration() {
        let mut f = FrostSurface::new(2000.0, 4096).unwrap();
        let amount = f.apply_disc(DVec3::Y, 0.4, 255).unwrap().newly_thawed_m2;
        let s = ForestSave::capture(world(), &f, wallet(amount), None).unwrap();
        assert_eq!(s.frost.version, FROST_VERSION);
        let loaded = decode(&encode(&s).unwrap()).unwrap();
        assert_eq!(loaded, s);
        assert_eq!(loaded.restore_frost().unwrap().face_resolution(), 4096);
    }
    #[test]
    fn malformed_and_foreign_frames_fail_before_restore() {
        let save = fine();
        let mut b = encode(&save).unwrap();
        b[..8].copy_from_slice(b"EISPLAN1");
        assert!(decode(&b).unwrap_err().contains("legacy/foreign"));
        let mut b = encode(&save).unwrap();
        b[8] = 99;
        assert!(decode(&b).unwrap_err().contains("schema"));
        let mut b = encode(&save).unwrap();
        b.pop();
        assert!(decode(&b).unwrap_err().contains("length"));
        let mut b = encode(&save).unwrap();
        b.push(0);
        assert!(decode(&b).unwrap_err().contains("length"));
        let mut b = encode(&save).unwrap();
        b[HEADER_LEN + 1] ^= 1;
        assert!(decode(&b).unwrap_err().contains("checksum"));
        let mut payload = postcard::to_stdvec(&save).unwrap();
        payload.push(0);
        assert!(
            decode(&frame(&payload).unwrap())
                .unwrap_err()
                .contains("trailing bytes")
        );
        let mut b = encode(&save).unwrap();
        b[10..18].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(decode(&b).is_err());
        assert!(decode(&[0; 7]).is_err());
        let b = encode(&save).unwrap();
        let mut other = world();
        other.seed += 1;
        assert!(
            decode_for_world(&b, &other)
                .unwrap_err()
                .contains("foreign Forest world")
        );
        let mut other = world();
        other.layout.recipe_digest[0] ^= 1;
        assert!(decode_for_world(&b, &other).is_err());
    }
    #[test]
    fn rejects_invalid_world_snapshot_wallet_and_progression() {
        let baseline = fine();
        let mut s = baseline.clone();
        s.world.radius_m = f64::NAN;
        assert!(encode(&s).is_err());
        let mut s = baseline.clone();
        s.world.terrain_version += 1;
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.world.layout.version += 1;
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.world.layout.origin_direction = [0.0; 3];
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.world.terrain.broad_wavelength_m = 0.0;
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.world.nominal_frost_thickness_m = 10.0;
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.frost.radius_m = 2001.0;
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.frost.version = FROST_VERSION;
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.frost.tiles[0].key.x = u32::MAX;
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.wallet.paid_area_m2 += 0.01;
        s.wallet.balance += 0.01;
        assert!(s.validate().unwrap_err().contains("paid area exceeds"));
        // Valid postcard framing is not a substitute for semantic validation.
        assert!(decode(&frame(&postcard::to_stdvec(&s).unwrap()).unwrap()).is_err());
        let mut s = baseline.clone();
        s.wallet.balance += 1.;
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.wallet.spent = -0.01;
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.wallet.owned_tools.push("atem".into());
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.wallet.owned_tools.push("does_not_exist".into());
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.wallet.selected_tool = "feuerstock".into();
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.wallet.owned_tools.push("plasmawerfer".into());
        assert!(s.validate().is_err());
        let mut s = baseline.clone();
        s.progression = Some(ForestProgression {
            schema: 1,
            completed_regions: vec![7],
            receipts: vec![ForestProgressReceipt {
                sequence: 1,
                region_id: Some(7),
                awarded: 100.0,
            }],
        });
        s.wallet.balance += 100.0;
        assert_eq!(decode(&encode(&s).unwrap()).unwrap(), s);
        s.progression
            .as_mut()
            .unwrap()
            .receipts
            .push(ForestProgressReceipt {
                sequence: 2,
                region_id: Some(7),
                awarded: 100.0,
            });
        s.wallet.balance += 100.0;
        assert!(s.validate().unwrap_err().contains("duplicate region"));
    }
    #[test]
    fn atomic_write_uses_own_temp_and_refuses_legacy_or_other_world() {
        let folder = std::env::temp_dir().join(format!(
            "forest-save-test-{}-{}",
            std::process::id(),
            TEMP_NONCE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&folder).unwrap();
        struct TestFolder(PathBuf);
        impl Drop for TestFolder {
            fn drop(&mut self) {
                for name in ["forest.dat", "legacy.dat"] {
                    let _ = fs::remove_file(self.0.join(name));
                }
                let _ = fs::remove_dir(&self.0);
            }
        }
        let _owned = TestFolder(folder.clone());
        let path = folder.join("forest.dat");
        let save = fine();
        write_atomic(&path, &save).unwrap();
        assert_eq!(read_save(&path).unwrap(), save);
        let mut updated = save.clone();
        updated.wallet.owned_tools.push("feuerstock".into());
        updated.wallet.selected_tool = "feuerstock".into();
        // Keep a valid accounting record; progression awarding supplies the
        // budget for this purchase, not a fabricated area payment.
        updated.progression = Some(ForestProgression {
            schema: 1,
            completed_regions: vec![7],
            receipts: vec![ForestProgressReceipt {
                sequence: 1,
                region_id: Some(7),
                awarded: 100.0,
            }],
        });
        updated.wallet.spent += 0.30;
        updated.wallet.balance += 99.70;
        write_atomic(&path, &updated).unwrap();
        assert_eq!(read_save(&path).unwrap(), updated);
        let old = fs::read(&path).unwrap();
        let mut foreign = updated.clone();
        foreign.world.seed += 1;
        assert!(write_atomic(&path, &foreign).is_err());
        assert_eq!(fs::read(&path).unwrap(), old);
        let mut sandbox = updated.clone();
        sandbox.wallet.sandbox = true;
        sandbox.wallet.balance += sandbox.wallet.spent;
        sandbox.wallet.spent = 0.0;
        assert!(write_atomic(&path, &sandbox).is_err());
        assert_eq!(fs::read(&path).unwrap(), old);
        let legacy = folder.join("legacy.dat");
        let legacy_bytes = b"EISPLAN1 legacy untouched fixture";
        fs::write(&legacy, legacy_bytes).unwrap();
        assert!(write_atomic(&legacy, &save).is_err());
        assert_eq!(fs::read(&legacy).unwrap(), legacy_bytes);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 2); // no orphan temp on success or rejection
    }
}
