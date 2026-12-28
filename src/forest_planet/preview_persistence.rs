//! E249 isolated Forest preview adapter. No legacy save path, no auto-save,
//! no replay of purchases or paid area at restore. The live economy provides
//! two narrow hooks for its private authoritative ledger. This adapter does
//! not make those mutations or own a second wallet.
use super::{
    preview_economy::ForestEconomy,
    save::{
        self, FOREST_LAYOUT_VERSION, FOREST_TOOL_CATALOG_VERSION, ForestSave, ForestWallet,
        ForestWorldIdentity, FrozenLayoutSettings,
    },
    terrain::{FOREST_TERRAIN_VERSION, ForestTerrain},
    thaw::FrostSurface,
};
use bevy::math::{DVec3, Vec3};
use std::{collections::BTreeSet, path::Path};

/// Separate preview filename, explicit caller-owned directory. The lower-level
/// codec additionally rejects foreign magic, mismatched worlds and modes.
pub const PREVIEW_SAVE_EXTENSION: &str = "forest-preview";

// Identity includes the compiled actual placement/support/road recipe, not a
// manually remembered label. Normalize Git checkout CRLF differences so an
// identical recipe on Windows/Linux is interchangeable. This is a conservative
// non-cryptographic identity: even a comment or cosmetic change in the layout
// source requires explicit confirmation/migration, rather than silently using
// a potentially incompatible save. Terrain uses its independent version and
// exact frozen settings. This is not an authentication/anti-cheat hash.
fn layout_recipe_digest() -> [u8; 32] {
    let source = include_bytes!("preview_layout.rs");
    let mut digest = [0; 32];
    for lane in 0..4 {
        let mut h = 0xcbf2_9ce4_8422_2325u64 ^ (lane as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        for (i, &byte) in source.iter().enumerate() {
            if byte == b'\r' && source.get(i + 1) == Some(&b'\n') {
                continue;
            }
            h = (h ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
        }
        digest[lane * 8..lane * 8 + 8].copy_from_slice(&h.to_le_bytes());
    }
    // E277 only changes walking geometry and doors. Building origins, roads,
    // vegetation seeds and terrain of the preceding beta are unchanged.
    // Scope the compatibility exception to this exact pair of source revisions.
    const COLLIDER_RECIPE: [u8; 32] = [
        154, 172, 223, 68, 49, 150, 31, 105, 89, 230, 122, 174, 249, 127, 15, 23, 176, 251, 247,
        64, 230, 72, 176, 18, 223, 5, 116, 21, 204, 213, 216, 174,
    ];
    const BETA_RECIPE: [u8; 32] = [
        202, 28, 197, 243, 102, 160, 26, 80, 111, 195, 4, 11, 156, 64, 207, 168, 100, 214, 130, 36,
        165, 130, 210, 127, 153, 151, 10, 110, 205, 242, 186, 215,
    ];
    if digest == COLLIDER_RECIPE {
        BETA_RECIPE
    } else {
        digest
    }
}

/// Capture the actual immutable sampler and currently selected tangent patch.
/// `up` is the already-normalized active Patch origin (not camera position).
/// Fixed procedural layout salts are included in the compiled recipe identity;
/// terrain/world seed is the versioned layout seed for this preview profile.
pub fn preview_world_identity(
    earth: &ForestTerrain,
    up: DVec3,
    half_extent_m: f64,
    nominal_frost_thickness_m: f64,
) -> Result<ForestWorldIdentity, String> {
    let identity = ForestWorldIdentity {
        seed: earth.seed(),
        radius_m: earth.radius_m(),
        terrain_version: FOREST_TERRAIN_VERSION,
        terrain: earth.settings().into(),
        layout: FrozenLayoutSettings {
            version: FOREST_LAYOUT_VERSION,
            layout_seed: earth.seed(),
            recipe_digest: layout_recipe_digest(),
            origin_direction: up.to_array(),
            patch_half_extent_m: half_extent_m,
        },
        nominal_frost_thickness_m,
    };
    identity.validate()?;
    Ok(identity)
}

fn verify_preview_identity(world: &ForestWorldIdentity) -> Result<(), String> {
    world.validate()?;
    if world.layout.recipe_digest != layout_recipe_digest()
        || world.layout.layout_seed != world.seed
    {
        return Err(
            "Forest preview identity does not match the compiled layout recipe/seed".into(),
        );
    }
    Ok(())
}
fn explicit_path(path: &Path) -> Result<(), String> {
    if !path
        .extension()
        .and_then(|v| v.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case(PREVIEW_SAVE_EXTENSION))
    {
        return Err(format!(
            "Forest preview needs a separate .{PREVIEW_SAVE_EXTENSION} destination"
        ));
    }
    Ok(())
}

// Exact live ownership prices are read through ForestEconomy, whose loader
// validates the same tracked balancing TOML used by the game. Compare with a
// narrow arithmetic tolerance because adding owned prices in sorted ID order
// may differ by a few ULP from chronological purchases.
fn money_matches(a: f64, b: f64) -> bool {
    a.is_finite()
        && b.is_finite()
        && (a - b).abs() <= (a.abs().max(b.abs()) * 64.0 * f64::EPSILON).max(1e-10)
}
fn area_matches(a: f64, b: f64) -> bool {
    a.is_finite()
        && b.is_finite()
        && a >= 0.0
        && b >= 0.0
        && (a - b).abs() <= (a.abs().max(b.abs()) * 2e-12).clamp(1e-10, 1e-4)
}

struct OwnedSelection {
    indices: Vec<usize>,
    selected: usize,
}
/// In the current preview every authoritative newly thawed receipt is paid,
/// including sandbox test heat. A lower or higher paid ledger is an unhandled
/// state, not permission to pay a difference on load. Future intentionally
/// unpaid story regions need an explicit versioned economy policy.
fn validate_wallet_against_config(
    wallet: &ForestWallet,
    economy: &ForestEconomy,
    authority_area: f64,
) -> Result<OwnedSelection, String> {
    if wallet.sandbox != economy.sandbox() {
        return Err("Forest preview sandbox/normal wallet mode mismatch".into());
    }
    if wallet.tool_catalog_version != FOREST_TOOL_CATALOG_VERSION {
        return Err("Forest preview wallet catalog mismatch".into());
    }
    let (startgeld, money_per_m2, _) = economy.persistence_terms();
    // These are exact deserialized TOML numbers, not computed sums. Any
    // balancing change to these terms must be explicitly migrated later.
    if wallet.starting_balance.to_bits() != startgeld.to_bits()
        || wallet.money_per_m2.to_bits() != money_per_m2.to_bits()
    {
        return Err("Forest preview wallet frozen starting money/area rate differs from current balancing.toml".into());
    }
    if !area_matches(wallet.paid_area_m2, authority_area) {
        return Err("Forest preview paid area does not match the authoritative thaw ledger".into());
    }
    let tools = economy.tools();
    let mut indices = Vec::with_capacity(wallet.owned_tools.len());
    let mut distinct = BTreeSet::new();
    let mut price_sum = 0.0;
    for id in &wallet.owned_tools {
        let (index, tool) = tools
            .iter()
            .enumerate()
            .find(|(_, t)| &t.id == id)
            .ok_or_else(|| format!("Forest preview unknown balancing tool ID {id}"))?;
        if !tool.supported || !distinct.insert(index) {
            return Err(format!(
                "Forest preview unsupported or duplicate owned tool {id}"
            ));
        }
        indices.push(index);
        price_sum += tool.price;
    }
    let selected = indices
        .iter()
        .copied()
        .find(|&index| tools[index].id == wallet.selected_tool)
        .ok_or_else(|| {
            format!(
                "Forest preview selected tool is not owned: {}",
                wallet.selected_tool
            )
        })?;
    if !indices.iter().any(|&i| tools[i].id == "atem") {
        return Err("Forest preview missing owned starting tool Atem".into());
    }
    let expected_spent = if wallet.sandbox { 0.0 } else { price_sum };
    if !money_matches(wallet.spent, expected_spent) {
        return Err("Forest preview spending ledger differs from current owned tool prices".into());
    }
    let gross = startgeld + wallet.paid_area_m2 * money_per_m2;
    if !gross.is_finite()
        || wallet.spent < 0.0
        || wallet.spent > gross + (gross.abs() * 64.0 * f64::EPSILON).max(1e-10)
        || !money_matches(wallet.balance, (gross - wallet.spent).max(0.0))
    {
        return Err(
            "Forest preview wallet balance disagrees with actual balancing and paid receipts"
                .into(),
        );
    }
    Ok(OwnedSelection { indices, selected })
}

/// Snapshot authoritative values from the actual active preview economy. No
/// purchase is re-priced during capture: the precise spent value comes from
/// the economy hook and cross-checks against currently owned prices.
pub fn capture_preview(
    world: &ForestWorldIdentity,
    frost: &FrostSurface,
    economy: &ForestEconomy,
) -> Result<ForestSave, String> {
    verify_preview_identity(world)?;
    let (starting_balance, money_per_m2, spent) = economy.persistence_terms();
    let mut wallet = ForestWallet {
        tool_catalog_version: FOREST_TOOL_CATALOG_VERSION,
        sandbox: economy.sandbox(),
        starting_balance,
        spent,
        money_per_m2,
        paid_area_m2: economy.area(),
        balance: economy.balance(),
        owned_tools: economy
            .tools()
            .iter()
            .enumerate()
            .filter(|(index, _)| economy.is_owned(*index))
            .map(|(_, tool)| tool.id.clone())
            .collect(),
        selected_tool: economy.selected().id.clone(),
    };
    wallet.canonicalize_ownership_order();
    validate_wallet_against_config(&wallet, economy, frost.thawed_area_m2())?;
    // Current native preview has no awarded story/progression ledger yet.
    ForestSave::capture(world.clone(), frost, wallet, None)
}

pub fn save_preview(
    path: &Path,
    world: &ForestWorldIdentity,
    frost: &FrostSurface,
    economy: &ForestEconomy,
) -> Result<(), String> {
    explicit_path(path)?;
    let snapshot = capture_preview(world, frost, economy)?;
    save::write_atomic(path, &snapshot)
}

// Optional visual layer for the local preview. The primary save stays byte-
// compatible with Beta 0.2 and is the sole source of area and wallet state.
// The complete V1 header identifies its schema, length and payload checksum.
const CROWN_MAGIC: [u8; 8] = *b"CROWNS01";
const MAX_CROWN_BYTES: u64 = 16 * 1024 * 1024;
type CrownLayer = ([u8; 8], [u8; 26], Vec<(u64, [f32; 3], f32)>);
fn save_header(path: &Path) -> Result<[u8; 26], String> {
    use std::io::Read;
    let mut bytes = [0; 26];
    std::fs::File::open(path)
        .and_then(|mut file| file.read_exact(&mut bytes))
        .map_err(|e| e.to_string())?;
    Ok(bytes)
}

pub fn save_tree_marks(
    path: &Path,
    marks: impl Iterator<Item = (u64, Vec3, f32)>,
) -> Result<(), String> {
    use std::{
        fs,
        io::{Read, Write},
    };
    explicit_path(path)?;
    let dest = path.with_extension("forest-preview.crowns");
    let layer: CrownLayer = (
        CROWN_MAGIC,
        save_header(path)?,
        marks.map(|(id, p, r)| (id, p.to_array(), r)).collect(),
    );
    if dest.try_exists().map_err(|e| e.to_string())? {
        let mut magic = [0; 8];
        if !fs::symlink_metadata(&dest)
            .map_err(|e| e.to_string())?
            .is_file()
            || fs::File::open(&dest)
                .and_then(|mut f| f.read_exact(&mut magic))
                .is_err()
            || magic != CROWN_MAGIC
        {
            return Err("foreign crown layer".into());
        }
    } else if layer.2.is_empty() {
        return Ok(());
    }
    let bytes = postcard::to_stdvec(&layer).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_CROWN_BYTES {
        return Err("oversized crown layer".into());
    }
    let tmp = dest.with_extension(format!("crowns.{}.tmp", std::process::id()));
    let mut out = fs::File::create_new(&tmp).map_err(|e| e.to_string())?;
    let result = out.write_all(&bytes).and_then(|_| out.sync_all());
    drop(out);
    if let Err(e) = result.and_then(|_| fs::rename(&tmp, &dest)) {
        let _ = fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(())
}

pub fn load_tree_marks(path: &Path) -> Result<Vec<(u64, Vec3, f32)>, String> {
    use std::io::{ErrorKind, Read};
    explicit_path(path)?;
    let dest = path.with_extension("forest-preview.crowns");
    let file = match std::fs::File::open(&dest) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_CROWN_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_CROWN_BYTES {
        return Err("oversized crown layer".into());
    }
    let (magic, header, rows): CrownLayer =
        postcard::from_bytes(&bytes).map_err(|e| e.to_string())?;
    if magic != CROWN_MAGIC || header != save_header(path)? {
        return Err("crown layer does not match save".into());
    }
    Ok(rows
        .into_iter()
        .map(|(id, p, r)| (id, Vec3::from_array(p), r))
        .collect())
}

/// A complete restored state built off to the side. The caller swaps the
/// world mask/economy together only after success and increments the mask
/// revision with dirty bounds None (full visible frost refresh). No partial
/// state mutation is possible on malformed files or incompatible balancing.
pub struct LoadedPreview {
    pub frost: FrostSurface,
    pub economy: ForestEconomy,
    pub paid_area_m2: f64,
}

/// Read an explicitly named Forest preview file, validate frozen world,
/// actual staged balancing and paid-authority ledger, then restore directly.
/// Crucially, never call `record_area`, `purchase`, or issue a ThawDelta from
/// the saved values. The economy's direct restore hook resets volatile
/// cooldowns conservatively (one full interval for explicit tools), and
/// discards any continuous carry, so reloading cannot fast-click to gain heat.
pub fn load_preview(
    path: &Path,
    expected_world: &ForestWorldIdentity,
    asset_root: &Path,
    sandbox: bool,
) -> Result<LoadedPreview, String> {
    explicit_path(path)?;
    verify_preview_identity(expected_world)?;
    let snapshot = save::read_save(path)?;
    snapshot.validate_for_world(expected_world)?;
    // Don't silently discard upcoming E248 receipt semantics. Current live
    // wallet has no progression payout fields; reject until they are wired.
    if snapshot.progression.is_some() {
        return Err("Forest preview cannot yet restore a progression receipt ledger".into());
    }
    let frost = snapshot.restore_frost()?;
    // This builds a fresh validated config/resource, not the live player's
    // economy. Direct assignment below replaces even its fresh starter debit.
    let mut economy = ForestEconomy::load(asset_root, sandbox)?;
    let owned = validate_wallet_against_config(&snapshot.wallet, &economy, frost.thawed_area_m2())?;
    let w = &snapshot.wallet;
    economy.restore_persisted_state(w.paid_area_m2, w.spent, &owned.indices, owned.selected)?;
    let (start, rate, spent) = economy.persistence_terms();
    if start.to_bits() != w.starting_balance.to_bits()
        || rate.to_bits() != w.money_per_m2.to_bits()
        || spent.to_bits() != w.spent.to_bits()
        || economy.area().to_bits() != w.paid_area_m2.to_bits()
        || !money_matches(economy.balance(), w.balance)
        || economy.sandbox() != w.sandbox
        || economy.selected().id != w.selected_tool
        || economy
            .tools()
            .iter()
            .enumerate()
            .any(|(i, _)| economy.is_owned(i) != owned.indices.contains(&i))
    {
        return Err(
            "Forest economy direct restore failed its authoritative wallet cross-check".into(),
        );
    }
    Ok(LoadedPreview {
        frost,
        economy,
        paid_area_m2: w.paid_area_m2,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{preview_economy::HeatPulse, thaw::FINE_FACE_RESOLUTION};
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        process::Command,
        sync::atomic::{AtomicU64, Ordering},
    };
    #[test]
    fn tree_layer_round_trip_is_optional_and_bound_to_one_save() {
        let root = TempRoot::new();
        let path = root.directory.join("crown.forest-preview");
        fs::write(&path, [11; 26]).unwrap();
        assert!(load_tree_marks(&path).unwrap().is_empty());
        let mark = (0xE281_0000_0000_0001, Vec3::new(1., 4., 2.), 0.5);
        save_tree_marks(&path, [mark].into_iter()).unwrap();
        assert_eq!(load_tree_marks(&path).unwrap(), vec![mark]);
        fs::write(&path, [12; 26]).unwrap();
        assert!(load_tree_marks(&path).is_err());
        save_tree_marks(&path, std::iter::empty()).unwrap();
        assert!(load_tree_marks(&path).unwrap().is_empty());
        assert_eq!(fs::read(path).unwrap(), vec![12; 26]);
    }
    static UNIQUE: AtomicU64 = AtomicU64::new(0);
    struct TempRoot {
        directory: PathBuf,
        original: Vec<u8>,
    }
    impl TempRoot {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!(
                "forest-preview-adapter-{}-{}",
                std::process::id(),
                UNIQUE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            // Exact committed config even in sparse test worktrees. Never
            // edit the repo's real balancing; drift tests change only this
            // owned temp copy.
            let output = Command::new("git")
                .args([
                    "-C",
                    env!("CARGO_MANIFEST_DIR"),
                    "show",
                    "HEAD:assets/balancing.toml",
                ])
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "tracked balancing.toml unavailable for persistence test: {:?}",
                output.stderr
            );
            fs::write(dir.join("balancing.toml"), &output.stdout).unwrap();
            Self {
                directory: dir,
                original: output.stdout,
            }
        }
        fn path(&self) -> PathBuf {
            self.directory.join("slot.forest-preview")
        }
        fn change_config(&self, from: &str, to: &str) {
            let source = std::str::from_utf8(&self.original).unwrap();
            assert!(source.contains(from));
            fs::write(
                self.directory.join("balancing.toml"),
                source.replacen(from, to, 1),
            )
            .unwrap();
        }
    }
    impl Drop for TempRoot {
        fn drop(&mut self) {
            for name in [
                "balancing.toml",
                "slot.forest-preview",
                "legacy.forest-preview",
                "foreign.dat",
            ] {
                let _ = fs::remove_file(self.directory.join(name));
            }
            let _ = fs::remove_dir(&self.directory);
        }
    }
    fn world() -> ForestWorldIdentity {
        let earth = ForestTerrain::new(42, 2000.0).unwrap();
        preview_world_identity(
            &earth,
            DVec3::new(
                -0.6288524263769303,
                -0.7537499999999999,
                0.19080241963834602,
            )
            .normalize(),
            140.0,
            0.15,
        )
        .unwrap()
    }
    fn pay(
        frost: &mut FrostSurface,
        economy: &mut ForestEconomy,
        center: DVec3,
        pulse: HeatPulse,
    ) -> f64 {
        let delta = frost
            .apply_budgeted_disc(center, pulse.radius_m as f64, pulse.budget_m2)
            .unwrap();
        economy.record_area(delta.newly_thawed_m2);
        delta.newly_thawed_m2
    }
    fn fresh_frost() -> FrostSurface {
        FrostSurface::new(2000.0, FINE_FACE_RESOLUTION).unwrap()
    }

    #[test]
    fn real_normal_economy_purchases_and_fine_frost_restore_once() {
        let root = TempRoot::new();
        let world = world();
        let mut frost = fresh_frost();
        let mut economy = ForestEconomy::load(&root.directory, false).unwrap();
        let mut last = None;
        for i in 0..32 {
            let p = (DVec3::X + DVec3::Z * (i as f64 * 0.2 / 2000.0)).normalize();
            let pulses = economy.tick_heat(1.0, true, true);
            assert_eq!(pulses.len(), 1);
            assert!((0.0099..=0.01).contains(&pay(&mut frost, &mut economy, p, pulses[0])));
            last = Some((p, pulses[0]));
        }
        assert_eq!(economy.purchase(1), Ok(true));
        assert!(economy.select(1));
        let saved = capture_preview(&world, &frost, &economy).unwrap();
        save_preview(&root.path(), &world, &frost, &economy).unwrap();
        let mut loaded = load_preview(&root.path(), &world, &root.directory, false).unwrap();
        assert_eq!(loaded.frost.snapshot(), frost.snapshot());
        assert_eq!(
            loaded.paid_area_m2.to_bits(),
            saved.wallet.paid_area_m2.to_bits()
        );
        assert_eq!(loaded.economy.area().to_bits(), economy.area().to_bits());
        assert_eq!(
            loaded.economy.balance().to_bits(),
            economy.balance().to_bits()
        );
        assert_eq!(loaded.economy.selected().id, "feuerstock");
        assert!(loaded.economy.is_owned(0) && loaded.economy.is_owned(1));
        assert_eq!(loaded.economy.purchase(1), Ok(false));
        assert_eq!(
            loaded.economy.balance().to_bits(),
            economy.balance().to_bits()
        );
        // Reload is not a way around the explicit tool cooldown.
        assert!(loaded.economy.tick_heat(0.001, true, true).is_empty());
        // The same actually restored frost receipt yields zero; no entry or
        // load calls replay the earlier paid area.
        let (p, old_pulse) = last.unwrap();
        assert_eq!(
            pay(&mut loaded.frost, &mut loaded.economy, p, old_pulse),
            0.0
        );
        assert_eq!(
            loaded.economy.balance().to_bits(),
            economy.balance().to_bits()
        );
        assert_eq!(
            capture_preview(&world, &loaded.frost, &loaded.economy).unwrap(),
            saved
        );
        println!(
            "FOREST_PREVIEW_SAVE paid_m2={:.9} balance={:.9} selected={} duplicate_after_load=0",
            loaded.paid_area_m2,
            loaded.economy.balance(),
            loaded.economy.selected().id
        );
    }
    #[test]
    fn actual_sandbox_wallet_stays_free_and_mode_isolated() {
        let root = TempRoot::new();
        let world = world();
        let mut frost = fresh_frost();
        let mut economy = ForestEconomy::load(&root.directory, true).unwrap();
        assert_eq!(economy.purchase(9), Ok(true));
        assert!(economy.select(9));
        let pulse = economy.tick_heat(0.05, true, true).pop().unwrap();
        assert!(pay(&mut frost, &mut economy, DVec3::Y, pulse) > 0.0);
        save_preview(&root.path(), &world, &frost, &economy).unwrap();
        let loaded = load_preview(&root.path(), &world, &root.directory, true).unwrap();
        assert!(loaded.economy.sandbox());
        assert!(loaded.economy.is_owned(9));
        assert_eq!(loaded.economy.selected().id, "lava_gun");
        assert_eq!(loaded.economy.persistence_terms().2, 0.0);
        assert_eq!(
            loaded.economy.balance().to_bits(),
            economy.balance().to_bits()
        );
        assert!(load_preview(&root.path(), &world, &root.directory, false).is_err());
    }
    #[test]
    fn balancing_drift_or_underpaid_ledger_never_mints_on_load() {
        let root = TempRoot::new();
        let world = world();
        let mut frost = fresh_frost();
        let mut economy = ForestEconomy::load(&root.directory, false).unwrap();
        let pulse = economy.tick_heat(0.01, true, true)[0];
        pay(&mut frost, &mut economy, DVec3::X, pulse);
        let saved = capture_preview(&world, &frost, &economy).unwrap();
        save_preview(&root.path(), &world, &frost, &economy).unwrap();
        let original = fs::read(root.path()).unwrap();
        root.change_config("geld_pro_m2 = 1.0", "geld_pro_m2 = 2.0");
        assert!(
            load_preview(&root.path(), &world, &root.directory, false)
                .err()
                .unwrap()
                .contains("frozen starting money/area rate")
        );
        root.change_config("preis = 0.01, m2_pro_s", "preis = 0.005, m2_pro_s");
        assert!(
            load_preview(&root.path(), &world, &root.directory, false)
                .err()
                .unwrap()
                .contains("spending ledger")
        );
        fs::write(root.directory.join("balancing.toml"), &root.original).unwrap();
        assert_eq!(fs::read(root.path()).unwrap(), original);
        let mut underpaid = saved.clone();
        underpaid.wallet.paid_area_m2 = 0.0;
        underpaid.wallet.balance = 0.0;
        save::write_atomic(&root.path(), &underpaid).unwrap(); // generic codec permits unpaid future story regions
        assert!(
            load_preview(&root.path(), &world, &root.directory, false)
                .err()
                .unwrap()
                .contains("paid area does not match")
        );
        let mut invalid_spend = saved.clone();
        invalid_spend.wallet.spent = 0.0;
        invalid_spend.wallet.balance += 0.01;
        save::write_atomic(&root.path(), &invalid_spend).unwrap();
        assert!(
            load_preview(&root.path(), &world, &root.directory, false)
                .err()
                .unwrap()
                .contains("spending ledger")
        );
    }
    #[test]
    fn explicit_extension_and_frozen_world_protect_other_files() {
        let root = TempRoot::new();
        let world = world();
        let frost = fresh_frost();
        let economy = ForestEconomy::load(&root.directory, false).unwrap();
        let foreign = root.directory.join("foreign.dat");
        fs::write(&foreign, b"EISPLAN1 other file").unwrap();
        assert!(save_preview(&foreign, &world, &frost, &economy).is_err());
        assert_eq!(fs::read(&foreign).unwrap(), b"EISPLAN1 other file");
        let legacy = root.directory.join("legacy.forest-preview");
        fs::write(&legacy, b"EISPLAN1 legacy file").unwrap();
        assert!(save_preview(&legacy, &world, &frost, &economy).is_err());
        assert_eq!(fs::read(&legacy).unwrap(), b"EISPLAN1 legacy file");
        save_preview(&root.path(), &world, &frost, &economy).unwrap();
        let mut different = world.clone();
        different.layout.recipe_digest[0] ^= 1;
        assert!(load_preview(&root.path(), &different, &root.directory, false).is_err());
        let mut different = world.clone();
        different.seed += 1;
        different.layout.layout_seed += 1;
        assert!(load_preview(&root.path(), &different, &root.directory, false).is_err());
        let mut different = world.clone();
        different.layout.origin_direction = [0.0, 1.0, 0.0];
        assert!(load_preview(&root.path(), &different, &root.directory, false).is_err());
    }
}
