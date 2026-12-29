//! E249 opt-in, normal-mode shared globe/garage persistence adapter.
//! No second wallet, heat receipt, migration, file writer or legacy activation.
//! The caller owns a real ValidatedGarageLedger and must install the detached
//! result with the matching story/network/object checkpoint, never separately.
//! Exact fine-field association is explicit. Never convert an older fleet
//! save or select its legacy file as a unified checkpoint.
use crate::{
    fleet_profiles::{FleetProfiles, ValidatedGarageLedger},
    global_save_adapter::{
        GlobalSaveProfile, LoadedGlobal, capture_global, prepare_global_restore,
    },
    preview_economy::ForestEconomy,
    save::ForestSave,
    thaw::{FINE_FACE_RESOLUTION, FrostSurface},
};
use std::path::Path;

/// Captured base frame and already-booked typed garage state. The outer
/// checkpoint must persist and validate the garage along with all frontiers.
pub struct CapturedGlobalFleet {
    pub forest: ForestSave,
    pub garage: ValidatedGarageLedger,
}

/// Complete detached base frame; installation must be one atomic state swap.
pub struct LoadedGlobalFleet {
    pub world: LoadedGlobal,
    pub profiles: FleetProfiles,
    pub garage: ValidatedGarageLedger,
}

fn validate_fleet(
    profiles: &FleetProfiles,
    garage: &ValidatedGarageLedger,
    face_resolution: u32,
    sandbox: bool,
) -> Result<(), String> {
    if sandbox
        || face_resolution != FINE_FACE_RESOLUTION
        || profiles.face_resolution != face_resolution
        || !garage.matches_profile(profiles)
    {
        return Err("global garage requires a matching normal-mode fine fleet profile".into());
    }
    Ok(())
}

fn rounding(a: f64, b: f64) -> f64 {
    64.0 * f64::EPSILON * a.abs().max(b.abs()).max(1.0)
}

/// Split the exact saved wallet spend into its independently proven tool and
/// vehicle/charge components. Live purchases can be interleaved, so adding
/// subtotals in a different order can differ by roundoff. Allow only the old
/// ledger's small arithmetic tolerance, and require an exactly reconstructible
/// saved total. No caller-supplied generic extra charge is accepted.
fn split_booked_spend(
    total: f64,
    tools: f64,
    garage: &ValidatedGarageLedger,
) -> Result<(f64, f64), String> {
    let fleet = garage.total_spent();
    let expected = tools + fleet;
    let tolerance = rounding(total, expected);
    if !total.is_finite()
        || !tools.is_finite()
        || !expected.is_finite()
        || total < 0.0
        || tools < 0.0
        || (total - expected).abs() > tolerance
    {
        return Err("global garage wallet does not match already booked tool and fleet costs".into());
    }
    if fleet == 0.0 {
        // Preserve the ordinary tool-only roundoff rule, with no separate
        // vehicle debit when the proven fleet subtotal is zero.
        if (total - tools).abs() <= rounding(total, tools) {
            return Ok((total, 0.0));
        }
        return Err("global wallet has no booked fleet costs".into());
    }
    // Prefer the canonical tool subtotal; if exact float addition cannot
    // reconstruct the original, try the actual fleet subtotal first instead.
    // The independently validated component totals must both still agree.
    for (tool_part, fleet_part) in [(tools, total - tools), (total - fleet, fleet)] {
        if tool_part.is_finite()
            && fleet_part.is_finite()
            && tool_part >= 0.0
            && fleet_part >= 0.0
            && (tool_part - tools).abs() <= rounding(tool_part, tools)
            && (fleet_part - fleet).abs() <= tolerance
            && (tool_part + fleet_part).to_bits() == total.to_bits()
        {
            return Ok((tool_part, fleet_part));
        }
    }
    Err("global garage spend cannot be reconstructed exactly".into())
}

/// Both capture and restore run this exact detached wallet reconstruction:
/// the tighter pay_vehicle affordability rule is not weakened on capture.
fn restore_booked_economy(
    economy: &ForestEconomy,
    paid_area_m2: f64,
    total_spent: f64,
    owned: &[usize],
    selected: usize,
    garage: &ValidatedGarageLedger,
) -> Result<ForestEconomy, String> {
    let tool_spent = economy.persisted_tool_subtotal(owned, selected)?;
    let (tools, fleet) = split_booked_spend(total_spent, tool_spent, garage)?;
    let mut detached = economy.detached_tool_restore(paid_area_m2, tools, owned, selected)?;
    if fleet > 0.0 {
        // This detached ledger has only tool spending. Do not replay buys,
        // charge operations, heat receipts or debit an installed full wallet.
        detached.pay_vehicle(fleet)?;
    }
    if detached.persistence_terms().2.to_bits() != total_spent.to_bits() {
        return Err("global garage spend reconstruction is not bit-exact".into());
    }
    Ok(detached)
}

/// Capture the same authoritative frost/wallet frame as the ordinary globe
/// adapter, with a matching typed garage. The ledger must be revalidated by
/// the caller from the current Garage (not a previous frame's cached proof).
pub fn capture_global_with_garage(
    profile: &GlobalSaveProfile,
    frost: &FrostSurface,
    economy: &ForestEconomy,
    profiles: &FleetProfiles,
    garage: ValidatedGarageLedger,
) -> Result<CapturedGlobalFleet, String> {
    validate_fleet(profiles, &garage, frost.face_resolution(), economy.sandbox())?;
    let forest = capture_global(profile, frost, economy)?;
    let mut owned: Vec<_> = (0..economy.tools().len())
        .filter(|&i| economy.is_owned(i))
        .collect();
    // Use the canonical saved ID order, identical to prepare_global_restore.
    owned.sort_by(|&a, &b| economy.tools()[a].id.cmp(&economy.tools()[b].id));
    let detached = restore_booked_economy(
        economy,
        forest.wallet.paid_area_m2,
        forest.wallet.spent,
        &owned,
        economy.selected_index(),
        &garage,
    )?;
    // Same frozen catalog, ownership and paid area; no second frost snapshot
    // is needed to verify that this captured wallet can actually be restored.
    if detached.balance().to_bits() != forest.wallet.balance.to_bits() {
        return Err("global garage captured wallet cannot be restored exactly".into());
    }
    Ok(CapturedGlobalFleet { forest, garage })
}

/// Restore a normal-mode frame only after validating the exact fleet profile,
/// ownership ledger and complete paid total. The ordinary global restore still
/// rejects fleet costs; the legacy vehicle slot still uses its own path.
/// No live economy is mutated: tool state is installed in the fresh detached
/// ledger, then the proven remaining spend is applied once to that ledger.
/// Never replay each buy/charge or debit an already restored full wallet.
pub fn restore_global_with_garage(
    profile: &GlobalSaveProfile,
    captured: &CapturedGlobalFleet,
    asset_root: &Path,
) -> Result<LoadedGlobalFleet, String> {
    let snapshot = &captured.forest;
    let profiles = FleetProfiles::load_for_global(asset_root, snapshot.frost.face_resolution)?;
    validate_fleet(
        &profiles,
        &captured.garage,
        snapshot.frost.face_resolution,
        snapshot.wallet.sandbox,
    )?;
    let mut prepared = prepare_global_restore(profile, snapshot, asset_root, false)?;
    prepared.economy = restore_booked_economy(
        &prepared.economy,
        snapshot.wallet.paid_area_m2,
        snapshot.wallet.spent,
        &prepared.owned,
        prepared.selected,
        &captured.garage,
    )?;
    let world = prepared.finish(profile, snapshot)?;
    Ok(LoadedGlobalFleet {
        world,
        profiles,
        garage: captured.garage.clone(),
    })
}
