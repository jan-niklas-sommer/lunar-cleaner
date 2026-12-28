//! Independent ForestSurfaceV1 vehicle slot. Restoring is a state replacement,
//! never a purchase, a heat operation or an income receipt.
use super::*;
use bevy::{app::AppExit, window::WindowCloseRequested};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Read, Write},
    path::Path,
};

const SLOT: &str = "Fahrstand/waldflotte-v1.bin";
const VERSION: u16 = 1;
const MAX_BYTES: u64 = 256 * 1024 * 1024;
const AUTOSAVE_S: f64 = 30.0;

#[derive(Serialize, Deserialize)]
struct Save {
    version: u16,
    fleet_version: u32,
    frost: thaw::FrostSnapshot,
    garage: Garage,
    starting_balance: f64,
    per_m2: f64,
    paid_area_m2: f64,
    tools_spent: f64,
    owned_tools: Vec<usize>,
    selected_tool: usize,
}

impl Save {
    fn validate(&self, f: &Fleet, play: &GlobePlay) -> Result<(), String> {
        if self.version != VERSION || self.fleet_version != f.profiles.version {
            return Err("Unbekannte Fahrzeug-Spielstand- oder Profilversion".into());
        }
        if self.frost.radius_m.to_bits() != play.frost.radius_m().to_bits()
            || self.frost.face_resolution != play.frost.face_resolution()
            || self.frost.face_resolution != f.profiles.face_resolution
        {
            return Err("Fahrstand gehört zu einem anderen Weltradius oder Frostraster".into());
        }
        let (start, rate, _) = play.economy.persistence_terms();
        if self.starting_balance != start || self.per_m2 != rate {
            return Err("Fahrstand benötigt das ursprüngliche Wirtschaftsprofil".into());
        }
        let g = &self.garage;
        let mut purchase_total = 0.0;
        for (i, p) in f.profiles.tiers.iter().enumerate() {
            if g.owned[i] {
                if i > 0 && !g.owned[i - 1] {
                    return Err(format!("Fehlende Vorstufe für {}", p.name));
                }
                purchase_total += p.price;
            }
            if !(0.0..=p.capacity_kwh).contains(&g.battery[i])
                || (!g.owned[i] && g.battery[i] != 0.0)
            {
                return Err(format!("Ungültiger Akkustand für {}", p.name));
            }
        }
        let gross = start + rate * self.paid_area_m2;
        let spent = self.tools_spent + g.paid + g.charge_cost;
        if purchase_total != g.paid
            || g.charge_cost < 0.0
            || (!g.owned[0] && g.charge_cost != 0.0)
            || !gross.is_finite()
            || !spent.is_finite()
            || spent > gross + (64.0 * f64::EPSILON * gross.abs()).max(1e-10)
        {
            return Err("Fahrstand hat eine ungültige Kauf- oder Ladebilanz".into());
        }
        Ok(())
    }
}

pub(super) fn restore(f: &mut Fleet, play: &mut GlobePlay) -> Result<(), String> {
    if play.economy.sandbox() {
        return Ok(());
    }
    let file = match fs::File::open(SLOT) {
        Ok(file) => file,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("{SLOT}: {e}")),
    };
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Fahrstand ist zu groß".into());
    }
    let (save, rest) =
        postcard::take_from_bytes::<Save>(&bytes).map_err(|e| format!("{SLOT}: {e}"))?;
    if !rest.is_empty() {
        return Err("Fremde Daten hinter dem Fahrstand".into());
    }
    save.validate(f, play)?;
    // Validate the wire version, sorted unique tiles and frost values before
    // touching either ledger. Rebuild dirty history without a reward delta.
    let frost = FrostSurface::from_snapshot(save.frost.clone())?;
    let thawed = frost.thawed_area_m2();
    let tolerance = (thawed.abs() * 2e-12).clamp(1e-10, 1e-4);
    if !thawed.is_finite() || (save.paid_area_m2 - thawed).abs() > tolerance {
        return Err("Bezahlte Fläche und Schneedecke stimmen nicht überein".into());
    }
    let grid = streaming::ChunkGrid::new(streaming::StreamingSettings::default().graph_face_side)?;
    let mut coverage = BTreeSet::new();
    remember(&mut coverage, &frost, grid, &save.frost.tiles)?;
    play.economy.restore_persisted_state(
        save.paid_area_m2,
        save.tools_spent,
        &save.owned_tools,
        save.selected_tool,
    )?;
    // Existing slots record purchase and charging subtotals separately.
    // Tools were restored above, so apply the fleet subtotal exactly once.
    play.economy
        .pay_vehicle(save.garage.paid + save.garage.charge_cost)?;
    play.frost = frost;
    play.coverage = Some(coverage);
    f.garage = save.garage;
    f.index = None;
    f.driven = false;
    f.dir = f.home;
    f.heading = f.home_heading;
    f.altitude = 0.0;
    f.reset();
    f.dirty = false;
    Ok(())
}

fn write(f: &Fleet, play: &GlobePlay) -> Result<(), String> {
    // A failed dirty-history merge must not replace the last reloadable slot.
    if play.fatal_visual {
        return Err(
            "Schneeverlauf unvollständig, letzter gültiger Fahrstand bleibt erhalten".into(),
        );
    }
    let e = &play.economy;
    let (starting_balance, per_m2, _) = e.persistence_terms();
    let tools_spent = e
        .tools()
        .iter()
        .enumerate()
        .filter(|(i, _)| e.is_owned(*i))
        .map(|(_, tool)| tool.price)
        .sum();
    let save = Save {
        version: VERSION,
        fleet_version: f.profiles.version,
        frost: play.frost.snapshot(),
        garage: f.garage.clone(),
        starting_balance,
        per_m2,
        paid_area_m2: e.area(),
        tools_spent,
        owned_tools: (0..e.tools().len()).filter(|&i| e.is_owned(i)).collect(),
        selected_tool: e.selected_index(),
    };
    save.validate(f, play)?;
    let bytes = postcard::to_stdvec(&save).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Fahrstand überschreitet die Speichergrenze".into());
    }
    let path = Path::new(SLOT);
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut file = fs::File::create_new(&temp).map_err(|e| e.to_string())?;
    let result = file.write_all(&bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(e) = result.and_then(|_| fs::rename(&temp, path)) {
        let _ = fs::remove_file(&temp);
        return Err(e.to_string());
    }
    Ok(())
}

pub(super) fn checkpoint(
    mut f: ResMut<Fleet>,
    play: Res<GlobePlay>,
    time: Res<Time<Real>>,
    mut exit: MessageReader<AppExit>,
    mut close: MessageReader<WindowCloseRequested>,
    mut last: Local<Option<(u64, f64, usize)>>,
) {
    if play.economy.sandbox() {
        return;
    }
    let quitting = exit.read().count() > 0 || close.read().count() > 0;
    let now = time.elapsed_secs_f64();
    let key = (
        play.revision,
        play.economy.persistence_terms().2,
        play.economy.selected_index(),
    );
    if !quitting && (now - f.saved_at < AUTOSAVE_S || (!f.dirty && *last == Some(key))) {
        return;
    }
    f.saved_at = now;
    match write(&f, &play) {
        Ok(()) => {
            *last = Some(key);
            f.dirty = false;
        }
        Err(e) => {
            f.dirty = true;
            f.msg = format!("Speichern fehlgeschlagen: {e}");
            error!("{SLOT}: {e}");
        }
    }
}
