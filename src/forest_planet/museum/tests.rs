use super::*;
use crate::{
    global_gas_sites::{GAS_SITE_RADIUS_M, GasCatalogue},
    layout::ForestLayoutSettings,
    terrain::WaterKind,
    thaw::{
        CompactFrostLimits, MAX_COMPACT_FROST_CODEC_BYTES, decode_compact_frost,
        encode_compact_frost,
    },
};
use std::{path::Path, sync::OnceLock};

fn build(seed: u64) -> (ForestTerrain, ForestLayout, Museum) {
    let settings = MuseumProfile::load(Path::new("assets")).unwrap();
    let terrain = ForestTerrain::new(seed, settings.radius_m()).unwrap();
    let layout = ForestLayout::new(&terrain, ForestLayoutSettings::default()).unwrap();
    let catalog = Museum::generate(&terrain, &layout, &settings, None).unwrap();
    (terrain, layout, catalog)
}

fn shared() -> &'static (ForestTerrain, ForestLayout, Museum) {
    static WORLD: OnceLock<(ForestTerrain, ForestLayout, Museum)> = OnceLock::new();
    WORLD.get_or_init(|| build(42))
}

#[test]
fn stable_across_reorder_and_multiple_real_globes() {
    let assets = Path::new("assets");
    let mut settings = MuseumProfile::load(assets).unwrap();
    let source = std::fs::read_to_string(assets.join("balancing.toml")).unwrap();
    let (begin, rest) = source
        .split_once("[[expedition.discovery.family]]")
        .unwrap();
    let (families, end) = rest.split_once("[expedition.achievements]").unwrap();
    let inverted = families
        .rsplit("[[expedition.discovery.family]]")
        .map(|s| format!("[[expedition.discovery.family]]{s}"))
        .collect::<String>();
    let reversed = MuseumProfile::parse(
        assets,
        &format!("{begin}{inverted}[expedition.achievements]{end}"),
    )
    .unwrap();
    let mut all = BTreeSet::new();
    let mut keys = BTreeSet::new();
    for seed in [42, 17, 91] {
        let (terrain, layout, catalog) = build(seed);
        let repeat = Museum::generate(&terrain, &layout, &reversed, None).unwrap();
        assert_eq!(catalog.sites(), repeat.sites());
        assert_eq!(catalog.key(), repeat.key());
        assert!(keys.insert(repeat.key().value()));
        let gas = GasCatalogue::derive(&terrain, &layout).unwrap();
        let mut districts = BTreeSet::new();
        let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
        for (i, site) in catalog.sites().iter().enumerate() {
            assert!(all.insert(site.id));
            districts.insert(site.id.village);
            let center = terrain.sample(site.direction).unwrap();
            assert_eq!(center.water, WaterKind::Dry);
            assert!(center.ground_position().distance(site.frame.origin_body()) < 1e-8);
            assert!(site.frame.vector_to_local(center.normal).distance(DVec3::Y) < 1e-8);
            assert!(layout.allows_vegetation(site.direction, site.reserved_m));
            let dist = |q| site.direction.angle_between(q) * terrain.radius_m();
            assert!((site.home_distance_m - dist(home.direction)).abs() < 1e-8);
            assert_eq!(site.home_district, site.id.village == home.node);
            assert!(
                gas.sites()
                    .all(|s| dist(s.direction) >= site.reserved_m + GAS_SITE_RADIUS_M)
            );
            for other in &catalog.sites()[..i] {
                assert!(
                    dist(other.direction) >= site.reserved_m + other.reserved_m + settings.gap_m
                );
            }
        }
        let counts: Vec<_> = Family::ALL
            .map(|f| catalog.sites.iter().filter(|s| s.id.family == f).count())
            .to_vec();
        assert_eq!(counts, [4, 2, 1, 4, 2, 2, 1]);
        assert!(districts.len() >= Family::ALL.len());
        println!(
            "Seed {seed}: {:?} in {} districts, {} footprint cells, profile {:016x}",
            counts,
            districts.len(),
            catalog
                .footprints
                .iter()
                .map(|p| p.cells.len())
                .sum::<usize>(),
            catalog.key().value()
        );
    }
    let (terrain, layout, catalog) = shared();
    let home = layout.villages().iter().find(|v| v.is_homebase).unwrap();
    assert_eq!(catalog.sites()[0].id.village, home.node);
    settings.release_percent = 100.;
    assert_ne!(
        catalog.key(),
        Museum::generate(terrain, layout, &settings, None)
            .unwrap()
            .key()
    );
}

#[test]
fn reject_bad_profiles_before_reveal() {
    let root = Path::new("assets");
    let text = std::fs::read_to_string(root.join("balancing.toml")).unwrap();
    for (from, to, key) in [
        (
            "abschluss_prozent = 98.0",
            "abschluss_prozent = nan",
            "welt.abschluss_prozent",
        ),
        ("min_gap_m = 4.0", "min_gap_m = -1.0", "min_gap_m"),
        (
            "attempts_per_family = 1800",
            "attempts_per_family = 0",
            "attempts_per_family",
        ),
        ("family = \"Dinosaur\"", "family = \"Fossil\"", "duplicate"),
        (
            "max_slope_deg = 26.0",
            "max_slope_deg = 91.0",
            "max_slope_deg",
        ),
        (
            "footprint_radius_m = 0.90",
            "footprint_radius_m = 0.0",
            "footprint_radius_m",
        ),
    ] {
        let error = MuseumProfile::parse(root, &text.replacen(from, to, 1))
            .err()
            .unwrap();
        assert!(error.contains(key), "{error}");
    }
    let (terrain, layout, catalog) = shared();
    let other = ForestTerrain::new(777, terrain.radius_m()).unwrap();
    let profile = MuseumProfile::load(root).unwrap();
    assert!(Museum::generate(&other, layout, &profile, None).is_err());
    assert!(
        catalog
            .project(&FrostSurface::new(terrain.radius_m(), 16).unwrap())
            .is_err()
    );
    assert!(
        catalog
            .project(&FrostSurface::new(terrain.radius_m() + 1., FINE_FACE_RESOLUTION).unwrap())
            .is_err()
    );
}

#[test]
fn exact_mask_no_centre_shortcut_no_plinth_reward_and_no_rollback() {
    let (terrain, _, catalog) = shared();
    let pristine = FrostSurface::new(terrain.radius_m(), FINE_FACE_RESOLUTION).unwrap();
    let mut surface = pristine.clone();
    let mut book = catalog.project(&surface).unwrap();
    let site = &catalog.sites()[0];
    let pos = site.frame.origin_body();
    assert_eq!(book.total(), 16);
    assert_eq!(book.recovered(), 0);
    // Physically melt a corner inside the model envelope but outside the
    // spiral mask. A simple bounding disk or guessed proxy would leak here.
    let outside = site.frame.local_to_body(DVec3::X * site.radius_m * 0.87);
    let delta = surface
        .apply_disc(outside, site.radius_m * 0.035, FULL_FROST)
        .unwrap();
    assert!(delta.newly_thawed_m2 > 0.);
    assert!(book.refresh(catalog, &surface, &delta).unwrap().is_empty());
    assert!(book.exposure(site.id).unwrap().under_ice());
    let first = surface
        .apply_disc(site.direction, site.radius_m * 0.15, FULL_FROST)
        .unwrap();
    assert!(book.refresh(catalog, &surface, &first).unwrap().is_empty());
    let current = book.exposure(site.id).unwrap();
    assert!(!current.under_ice() && current.fraction() < 0.5);
    assert!(!book.contains(site.id));
    let before = book.clone();
    assert!(book.refresh(catalog, &pristine, &first).is_err());
    assert_eq!(book, before);
    let delta = surface
        .apply_disc(site.direction, site.radius_m, FULL_FROST)
        .unwrap();
    assert_eq!(book.refresh(catalog, &surface, &delta).unwrap(), [site.id]);
    assert!(book.refresh(catalog, &surface, &delta).unwrap().is_empty());
    assert_eq!(book, catalog.project(&surface).unwrap());
    assert_eq!(book.counts(Family::Fossil), (1, 4));
    assert_eq!(terrain.ground_position(site.direction).unwrap(), pos);
    let mut foreign = delta;
    foreign.version = 0;
    assert!(book.refresh(catalog, &surface, &foreign).is_err());
}

#[test]
fn all_seven_families_exact_threshold_and_compact_rejoin() {
    let (terrain, _, catalog) = shared();
    let radius = terrain.radius_m();
    let mut frost = FrostSurface::new_compact(radius, FINE_FACE_RESOLUTION).unwrap();
    let mut book = catalog.project(&frost).unwrap();
    let cutoff = (catalog.threshold() * f64::from(FULL_FROST) / 100.).ceil() as u8;
    for (i, site) in catalog.sites().iter().enumerate() {
        let r = site.reserved_m;
        let delta = frost.apply_disc(site.direction, r, cutoff - 1).unwrap();
        assert!(book.refresh(catalog, &frost, &delta).unwrap().is_empty());
        assert!(book.exposure(site.id).unwrap().fraction() * 100. < catalog.threshold());
        assert_eq!(book.recovered(), i);
        let delta = frost.apply_disc(site.direction, r, 1).unwrap();
        assert_eq!(book.refresh(catalog, &frost, &delta).unwrap(), [site.id]);
        assert_eq!(book.recovered(), i + 1);
    }
    assert_eq!(book.recovered(), book.total());
    let limits = CompactFrostLimits {
        clear_runs: 100_000,
        mixed_tiles: 100_000,
        mixed_bytes: 25_600_000,
    };
    let bytes = encode_compact_frost(&frost, limits, MAX_COMPACT_FROST_CODEC_BYTES).unwrap();
    let joined = decode_compact_frost(
        &bytes,
        radius,
        FINE_FACE_RESOLUTION,
        limits,
        MAX_COMPACT_FROST_CODEC_BYTES,
    )
    .unwrap();
    assert_eq!(book, catalog.project(&joined).unwrap());
    println!(
        "{} recovered from {} compact frost bytes, no new save fields",
        book.total(),
        bytes.len()
    );
}

#[test]
fn compact_keys_replay_disconnect_and_equal_count_replacement() {
    use crate::global_coop_adapter::GuestFrostUpdate::{ChangedKeys, Full, Unchanged};
    let (terrain, _, catalog) = build(42);
    let [a, b] = [catalog.sites[0].clone(), catalog.sites[1].clone()];
    let fresh = || FrostSurface::new_compact(terrain.radius_m(), FINE_FACE_RESOLUTION).unwrap();
    let mut surface = fresh();
    let mut case = MuseumCase::new(catalog, &surface).unwrap();
    assert_eq!(
        case.follow(Some(&surface), &Unchanged),
        Ok(BookChange::Unchanged)
    );
    let delta = surface
        .apply_disc(a.direction, a.radius_m * 2., FULL_FROST)
        .unwrap();
    assert!(surface.compact_storage().unwrap().clear_runs > 0);
    let update = ChangedKeys(delta.changed_tiles.iter().map(|t| t.key).collect());
    assert_eq!(
        case.follow(Some(&surface), &update),
        Ok(BookChange::Updated)
    );
    let a_mask = case.displayed();
    assert!(case.confirmed().unwrap().contains(a.id));
    assert_eq!(
        case.follow(Some(&surface), &update),
        Ok(BookChange::Updated)
    );
    assert_eq!(case.displayed(), a_mask);
    assert!(case.observe(&surface, &delta).unwrap().is_empty());
    let mut page = book::Journal::default();
    page.show(&case, Some(a.id));
    page.navigate(&case, book::PageAction::Study);
    page.hover = Some(book::PageAction::Close);
    assert_eq!(page.study_id(&case), Some(a.id));
    assert_eq!(case.follow(None, &Full), Ok(BookChange::Detached));
    page.reconcile(Some(&case));
    assert!(!page.open && !page.study && page.hover.is_none() && page.selected.is_none());
    assert!(case.confirmed().is_none());
    assert!(case.observe(&surface, &delta).is_err());
    assert_eq!(
        case.follow(Some(&surface), &update),
        Ok(BookChange::Replaced)
    );
    assert_eq!(case.displayed(), a_mask);

    page.show(&case, Some(a.id));
    page.navigate(&case, book::PageAction::Study);
    // Same world and count. Only the identity changes.
    let mut other = fresh();
    other
        .apply_disc(b.direction, b.radius_m * 2., FULL_FROST)
        .unwrap();
    assert_eq!(case.follow(Some(&other), &Full), Ok(BookChange::Replaced));
    assert_ne!(case.displayed(), a_mask);
    page.reconcile(Some(&case));
    assert!(page.open && !page.study);
    assert_eq!(page.selected, Some(b.id));
    page.navigate(&case, book::PageAction::Study);
    assert_eq!(page.study_id(&case), Some(b.id));
    let latest = case.confirmed().unwrap();
    assert!(latest.contains(b.id) && !latest.contains(a.id));
    assert_eq!(latest.recovered(), 1);
    let invalid = FrostSurface::new(terrain.radius_m() * 2., FINE_FACE_RESOLUTION).unwrap();
    assert!(case.follow(Some(&invalid), &Unchanged).is_err());
    assert!(case.confirmed().is_none());
    case.follow(Some(&other), &Full).unwrap();
    assert!(case.observe(&invalid, &delta).is_err());
    assert!(case.confirmed().is_none());
    case.follow(Some(&other), &Full).unwrap();
    assert!(case.follow(Some(&invalid), &Full).is_err());
    assert!(case.confirmed().is_none());
}
