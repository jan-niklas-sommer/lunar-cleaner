//! Independent ForestSurfaceV1 vehicle slot. Restoring is a state replacement,
//! never a purchase, a heat operation or an income receipt.
use super::*;
use crate::{
    global_decor_stream::DecorId,
    global_object_frost::{
        ConfirmedObjectFrostRead, GlobalObjectMarks, MAX_OBJECT_MARKS, ObjectMarkEntry,
        ObjectMarkSnapshot,
    },
    layout::{FOREST_LAYOUT_VERSION, NodeId, VegetationId},
    preview_world_placements::{PlacementId, place_village},
    terrain::FOREST_TERRAIN_VERSION,
};
use bevy::{app::AppExit, window::WindowCloseRequested};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{ErrorKind, Read, Write},
    path::Path,
};

const SLOT: &str = "Fahrstand/waldflotte-v1.bin";
// The path is stable. V1 ends after selected_tool. V2 appends the world
// identity and canonical object snapshot to the same atomic record.
const LEGACY_VERSION: u16 = 1;
const VERSION: u16 = 2;
const OBJECT_RECORD_LEN: usize = 30;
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
        if !matches!(self.version, LEGACY_VERSION | VERSION)
            || self.fleet_version != f.profiles.version
        {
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

// The global checkpoint codec is private to the story graph. Keep its exact
// little-endian count and row format here, including mark insertion order.
// These are serialization adapters only. GlobalObjectMarks owns all state.
#[derive(Serialize, Deserialize)]
struct ObjectHeader {
    seed: u64,
    terrain_version: u32,
    layout_version: u32,
    #[serde(with = "postcard::fixint::le")]
    revision: u64,
    #[serde(with = "postcard::fixint::le")]
    count: u32,
}

#[derive(Serialize, Deserialize)]
struct ObjectRow {
    kind: u8,
    #[serde(with = "postcard::fixint::le")]
    key: u64,
    #[serde(with = "postcard::fixint::le")]
    village: u32,
    slot: u8,
    point_m: [f32; 3],
    radius_m: f32,
}

fn encode(
    save: &Save,
    layout: &ForestLayout,
    marks: &ObjectMarkSnapshot,
) -> Result<Vec<u8>, String> {
    if save.version != VERSION || marks.entries.len() > MAX_OBJECT_MARKS {
        return Err("Ungültige Fahrstandversion oder zu viele Objektmarken".into());
    }
    let header = ObjectHeader {
        seed: layout.seed(),
        terrain_version: FOREST_TERRAIN_VERSION,
        layout_version: FOREST_LAYOUT_VERSION,
        revision: marks.revision,
        count: marks.entries.len() as u32,
    };
    let mut bytes = postcard::to_stdvec(&(save, header)).map_err(|e| e.to_string())?;
    bytes.reserve(marks.entries.len() * OBJECT_RECORD_LEN);
    for mark in &marks.entries {
        let (kind, key, village, slot) = match mark.id {
            DecorId::Vegetation(id) => (0, id.0, 0, 0),
            DecorId::Building(id) => (1, id.seed, id.village.0, id.slot),
            DecorId::Road(_) => return Err("Straße kann keine Objektmarke tragen".into()),
        };
        let row = ObjectRow {
            kind,
            key,
            village,
            slot,
            point_m: mark.point_m.to_array(),
            radius_m: mark.radius_m,
        };
        bytes = postcard::to_extend(&row, bytes).map_err(|e| e.to_string())?;
    }
    Ok(bytes)
}

fn decode(
    bytes: &[u8],
    layout: &ForestLayout,
    terrain: &ForestTerrain,
) -> Result<(Save, GlobalObjectMarks), String> {
    let (save, rest) =
        postcard::take_from_bytes::<Save>(bytes).map_err(|e| format!("{SLOT}: {e}"))?;
    match save.version {
        LEGACY_VERSION if rest.is_empty() => return Ok((save, GlobalObjectMarks::default())),
        LEGACY_VERSION => return Err("Fremde Daten hinter dem Fahrstand".into()),
        VERSION => (),
        _ => return Err("Unbekannte Fahrzeug-Spielstandversion".into()),
    }
    let (header, rows) = postcard::take_from_bytes::<ObjectHeader>(rest)
        .map_err(|e| format!("Fehlende Objektmarkendaten im Fahrstand: {e}"))?;
    if !layout.matches_terrain(terrain)
        || header.seed != layout.seed()
        || header.terrain_version != FOREST_TERRAIN_VERSION
        || header.layout_version != FOREST_LAYOUT_VERSION
        || save.frost.radius_m.to_bits() != layout.radius_m().to_bits()
    {
        return Err("Objektmarken gehören zu einer anderen Spielwelt".into());
    }
    let count = header.count as usize;
    if count > MAX_OBJECT_MARKS
        || rows.len() != count * OBJECT_RECORD_LEN
        || (count == 0 && header.revision != 0)
    {
        return Err("Ungültige Anzahl oder Länge der Objektmarken".into());
    }
    let mut entries = Vec::with_capacity(count);
    for row in rows.chunks_exact(OBJECT_RECORD_LEN) {
        let row = postcard::from_bytes::<ObjectRow>(row).map_err(|e| e.to_string())?;
        let id = match row.kind {
            0 if row.village == 0 && row.slot == 0 => DecorId::Vegetation(VegetationId(row.key)),
            1 => DecorId::Building(PlacementId {
                seed: row.key,
                village: VillageId(row.village),
                slot: row.slot,
            }),
            _ => return Err("Unbekannte oder ungültige Objektkennung".into()),
        };
        entries.push(ObjectMarkEntry {
            id,
            point_m: Vec3::from_array(row.point_m),
            radius_m: row.radius_m,
        });
    }

    // Only touched villages and cells need placement. Residency and entity
    // IDs are deliberately irrelevant when reloading at the home station.
    let mut vegetation = BTreeMap::<NodeId, BTreeSet<VegetationId>>::new();
    let mut buildings = BTreeMap::<VillageId, BTreeSet<PlacementId>>::new();
    let snapshot = ObjectMarkSnapshot {
        revision: header.revision,
        entries,
    };
    let marks = GlobalObjectMarks::from_snapshot(snapshot, |id| match id {
        DecorId::Vegetation(id) => {
            let Ok(cell) = u32::try_from(id.0 >> 16) else {
                return false;
            };
            if cell as usize >= layout.coarse_cell_count() {
                return false;
            }
            vegetation
                .entry(NodeId(cell))
                .or_insert_with(|| {
                    layout
                        .vegetation_for_cell(terrain, NodeId(cell))
                        .into_iter()
                        .map(|anchor| anchor.id)
                        .collect()
                })
                .contains(&id)
        }
        DecorId::Building(id) => {
            id.seed == layout.seed()
                && buildings
                    .entry(id.village)
                    .or_insert_with(|| {
                        place_village(layout, terrain, id.village)
                            .map(|v| v.buildings.into_iter().map(|b| b.id).collect())
                            .unwrap_or_default()
                    })
                    .contains(&id)
        }
        DecorId::Road(_) => false,
    })
    .map_err(|e| format!("Ungültige Objektmarken im Fahrstand: {e:?}"))?;
    Ok((save, marks))
}

pub(super) fn restore(
    f: &mut Fleet,
    play: &mut GlobePlay,
    layout: &ForestLayout,
    terrain: &ForestTerrain,
) -> Result<(), String> {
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
    let (save, object_marks) = decode(&bytes, layout, terrain)?;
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
    play.object_marks = object_marks;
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

fn write(f: &Fleet, play: &GlobePlay, layout: &ForestLayout) -> Result<(), String> {
    if play.economy.sandbox() {
        return Ok(());
    }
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
    let bytes = encode(&save, layout, &play.object_marks.snapshot())?;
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
    world: Res<WorldView>,
    time: Res<Time<Real>>,
    mut exit: MessageReader<AppExit>,
    mut close: MessageReader<WindowCloseRequested>,
    mut last: Local<Option<(u64, u64, f64, usize)>>,
) {
    if play.economy.sandbox() {
        return;
    }
    let quitting = exit.read().count() > 0 || close.read().count() > 0;
    let now = time.elapsed_secs_f64();
    let key = (
        play.revision,
        play.object_marks.revision(),
        play.economy.persistence_terms().2,
        play.economy.selected_index(),
    );
    if !quitting && (now - f.saved_at < AUTOSAVE_S || (!f.dirty && *last == Some(key))) {
        return;
    }
    f.saved_at = now;
    match write(&f, &play, &world.layout) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v1_and_v2_share_the_career_and_only_restore_seeded_object_ids() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        let profiles = FleetProfiles::load(&root).unwrap();
        // Exercise the alternate reference world from the placement tests.
        // Production always uses the layout and terrain supplied by the caller.
        let terrain = ForestTerrain::new(95, RADIUS).unwrap();
        let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        let building = place_village(&layout, &terrain, home.id).unwrap().buildings[0].id;
        let tree = (0..layout.coarse_cell_count())
            .find_map(|cell| {
                layout
                    .vegetation_for_cell(&terrain, NodeId(cell as u32))
                    .first()
                    .map(|t| t.id)
            })
            .unwrap();
        let mut save = Save {
            version: LEGACY_VERSION,
            fleet_version: profiles.version,
            frost: FrostSurface::new(RADIUS, profiles.face_resolution)
                .unwrap()
                .snapshot(),
            garage: Garage::new(&profiles, false),
            starting_balance: profiles.tiers[0].price,
            per_m2: 1.,
            paid_area_m2: 0.,
            tools_spent: 0.,
            owned_tools: vec![0],
            selected_tool: 0,
        };
        save.garage.owned[0] = true;
        save.garage.battery[0] = profiles.tiers[0].capacity_kwh * 0.5;
        save.garage.paid = profiles.tiers[0].price;
        let legacy = postcard::to_stdvec(&save).unwrap();
        let (old, empty) = decode(&legacy, &layout, &terrain).unwrap();
        assert_eq!(postcard::to_stdvec(&old).unwrap(), legacy);
        assert!(empty.snapshot().entries.is_empty());
        assert_eq!(empty.revision(), 0);
        let mut trailing = legacy;
        trailing.push(0);
        assert!(decode(&trailing, &layout, &terrain).is_err());

        save.version = VERSION;
        let blank = encode(&save, &layout, &empty.snapshot()).unwrap();
        let (base, blank_marks) = decode(&blank, &layout, &terrain).unwrap();
        assert_eq!(blank_marks.snapshot(), empty.snapshot());
        let marks = ObjectMarkSnapshot {
            revision: 5,
            entries: vec![
                ObjectMarkEntry {
                    id: DecorId::Vegetation(tree),
                    point_m: Vec3::Y,
                    radius_m: 0.3,
                },
                ObjectMarkEntry {
                    id: DecorId::Building(building),
                    point_m: Vec3::X,
                    radius_m: 0.5,
                },
                ObjectMarkEntry {
                    id: DecorId::Building(building),
                    point_m: -Vec3::X,
                    radius_m: 0.125,
                },
            ],
        };
        let bytes = encode(&save, &layout, &marks).unwrap();
        assert_eq!(
            bytes.len(),
            blank.len() + marks.entries.len() * OBJECT_RECORD_LEN
        );
        let (restored, objects) = decode(&bytes, &layout, &terrain).unwrap();
        assert_eq!(objects.snapshot(), marks);
        // No changes to frost, area, payments, garage or selected tools.
        assert_eq!(
            postcard::to_stdvec(&restored).unwrap(),
            postcard::to_stdvec(&base).unwrap()
        );
        assert_eq!(
            encode(&restored, &layout, &objects.snapshot()).unwrap(),
            bytes
        );

        assert!(decode(&bytes[..bytes.len() - 1], &layout, &terrain).is_err());
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(decode(&trailing, &layout, &terrain).is_err());
        let mut wrong_seed = bytes.clone();
        wrong_seed[postcard::to_stdvec(&save).unwrap().len()] ^= 1;
        assert!(decode(&wrong_seed, &layout, &terrain).is_err());
        let mut oversized = bytes;
        oversized[blank.len() - 4..blank.len()].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode(&oversized, &layout, &terrain).is_err());
        let invalid = |edit: fn(&mut ObjectMarkSnapshot)| {
            let mut bad = marks.clone();
            edit(&mut bad);
            let payload = encode(&save, &layout, &bad).unwrap();
            assert!(decode(&payload, &layout, &terrain).is_err());
        };
        invalid(|m| m.entries[0].id = DecorId::Vegetation(VegetationId(u64::MAX)));
        invalid(|m| {
            let DecorId::Building(ref mut id) = m.entries[1].id else {
                unreachable!()
            };
            id.slot = u8::MAX;
        });
        invalid(|m| m.entries[0].radius_m = f32::NAN);
        invalid(|m| m.entries.reverse());
        invalid(|m| m.revision = 1);
    }
}
