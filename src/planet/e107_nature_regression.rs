//! E107 CPU regression; uses two independent Bevy Worlds and the real E103
//! loopback transport. No AssetServer, renderer, GPU, fake depth, or model spawn.
use super::*;
use crate::{
    balancing::strata::{ToolFamily, WorldSeed},
    economy::ledger::Ledger,
    input::Toasts,
    net::sync::{HostInfo, NetRequest, NetRequests, NetStatus, SyncPlugin},
    planet::excavation::VolumeHit,
    session::{
        ReplicateAppExt, Role, SessionPlugin, begin_volume_session,
        types::{Cause, HitShape, PlayerId, SurfaceHit},
    },
    shop::Inventory,
    tools::thermal::ThermalHit,
};
use bevy::time::TimeUpdateStrategy;

// Independent oracle from the existing reviewed screenshots/logs, not from
// the result under test. Positions are regenerated from seed, never injected.
// First six from d0aaec9, last pair from the 16009ac ecotone on a real hex edge.
type Site = (u32, u8, u32, u32, Biome, &'static str);
const SITES: [Site; 8] = [
    (852, 4, 668, 1157, Biome::Conifer, "pine_b"),
    (1192, 4, 943, 477, Biome::Coast, "birch_a"),
    (42, 4, 1042, 938, Biome::Dryland, "pine_sparse"),
    (980, 2, 784, 695, Biome::Mountain, "stone_tall"),
    (1314, 4, 535, 889, Biome::Volcanic, "basalt_spire"),
    (1317, 4, 400, 848, Biome::Fungal, "fungus_spire"),
    (899, 2, 1030, 822, Biome::Conifer, "birch_a"),
    (881, 2, 1032, 824, Biome::Mountain, "stone_cluster"),
];

fn headless() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        bevy::state::app::StatesPlugin,
        SessionPlugin,
        SyncPlugin,
    ))
    .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(
        1.0 / 30.0,
    )))
    .init_resource::<Toasts>()
    .replicate::<Ledger>("konto")
    .replicate::<Inventory>("bestand")
    .replicate::<Fleet>("flotte");
    app
}
fn request(app: &mut App, action: NetRequest) {
    app.world_mut().resource_mut::<NetRequests>().0.push(action);
    app.update();
}
fn pump_until(host: &mut App, peer: &mut App, why: &str, until: impl Fn(&World, &World) -> bool) {
    let t = Instant::now();
    loop {
        host.update();
        peer.update();
        if until(host.world(), peer.world()) {
            return;
        }
        let status = peer.world().resource::<NetStatus>();
        assert!(!matches!(status, NetStatus::Lost(_)), "{why}: {status:?}");
        assert!(
            t.elapsed() < Duration::from_secs(90),
            "{why}: host {:?}, guest {status:?}",
            host.world().resource::<NetStatus>()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
}
fn join(host: &mut App) -> App {
    let info = host.world().resource::<HostInfo>();
    let action = NetRequest::Join {
        address: format!("127.0.0.1:{}", info.port.expect("bound host port")),
        code: info.code.clone().expect("host invitation"),
    };
    let mut peer = headless();
    request(&mut peer, action);
    pump_until(host, &mut peer, "guest did not install/catch up", |_, g| {
        *g.resource::<NetStatus>() == NetStatus::Connected && *g.resource::<Role>() == Role::Guest
    });
    peer
}
fn sampler(v: &VolumeRound, g: &PlanetGrid) -> RegrowthSampler {
    RegrowthSampler::new(
        v.profile.seed.decoration(),
        g.radius(),
        v.profile.strata.bewuchs.clone(),
    )
    .unwrap()
}
fn site_id(s: Site) -> CandidateId {
    CandidateId {
        face: s.1,
        x: s.2,
        y: s.3,
    }
}
fn regenerated(s: Site, sampler: &RegrowthSampler, grid: &PlanetGrid) -> Candidate {
    sampler
        .candidates(grid, HexId(s.0))
        .unwrap()
        .into_iter()
        .find(|c| c.id == site_id(s))
        .expect("native candidate in its production owner field")
}
fn clear_sites(world: &mut World) {
    // Deliberately accelerated test fixture; actual hit -> excavation -> receipt
    // -> dirty fields, never direct changes to depth/ledger/replicated state.
    world.increment_change_tick();
    world.resource_scope(|world, mut ice: Mut<IceWorld>| {
        world.resource_scope(|world, mut ledger: Mut<Ledger>| {
            let g = world.resource::<PlanetGrid>();
            let v = ice.volume_mut().unwrap();
            let sampler = sampler(v, g);
            let d = SITES.map(|s| regenerated(s, &sampler, g).direction);
            let midpoint = (d[6] + d[7]).normalize();
            for center in d[..6].iter().copied().chain([midpoint]) {
                let t = ThermalHit {
                    family: ToolFamily::Plasma,
                    energy_uj: 400_000_000_000,
                };
                let hit = VolumeHit {
                    surface: SurfaceHit {
                        cause: Cause::Player(PlayerId::HOST),
                        shape: HitShape::Disc {
                            center,
                            radius_m: 8.,
                        },
                        max_area_m2: None,
                        thermal: Some(t),
                    },
                    thermal: t,
                };
                let (_, receipt) = v
                    .process(g, world.resource::<Balancing>(), &mut ledger, &[hit])
                    .unwrap();
                assert!(receipt.is_some(), "no work at native site {center}");
            }
            assert!(ledger.earned > 0. && v.removed_m3() > 0.);
        })
    })
}
type Groups = BTreeMap<GrowthGroup, BTreeMap<CandidateId, CandidateView>>;
fn records(world: &World) -> Groups {
    let g = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume().unwrap();
    let m = NatureManifest::parse(include_str!("../../assets/nature/manifest.toml")).unwrap();
    let generator = sampler(v, g);
    let mut eval = RegrowthEvaluator::new(g, v, Some(world.resource::<HomeBase>()), &generator);
    let mut out = Groups::new();
    // Read the same sparse touched fields as the production view on rejoin.
    for (hex, _) in v.excavation.field_ledgers() {
        for c in generator.candidates(g, hex).unwrap() {
            if let Some(record) =
                view_candidate(v, &v.biome, &m, &mut eval, c, &ExclusionZones::default()).unwrap()
                && record.growth.stage == GrowthStage::Released
            {
                let sample = v.sample(g, c.direction).unwrap();
                assert_eq!(sample.remaining_m, 0.);
                assert_eq!(record.growth.normal, sample.normal);
                assert!(
                    record
                        .growth
                        .ground_pos
                        .distance(c.direction * sample.ground_radius_m)
                        < 1e-8
                );
                assert!(
                    out.entry(c.group)
                        .or_default()
                        .insert(c.id, record)
                        .is_none()
                );
            }
        }
    }
    out
}
fn expected(world: &World) -> Groups {
    let groups = records(world);
    let g = world.resource::<PlanetGrid>();
    let v = world.resource::<IceWorld>().volume().unwrap();
    let generator = sampler(v, g);
    for s in SITES {
        let c = regenerated(s, &generator, g);
        let rec = &groups[&c.group][&c.id];
        assert_eq!((rec.biome, rec.key.as_str()), (s.4, s.5));
    }
    groups
}

// Native review of pixels is separate. This function checks both sides of
// an actual field edge in a blended zone; a per-field palette step fails.
fn ecotone(w: &World) -> [crate::planet::biomes::BiomeWeights; 2] {
    let g = w.resource::<PlanetGrid>();
    let v = w.resource::<IceWorld>().volume().unwrap();
    let sampler = sampler(v, g);
    let [a, b] = [SITES[6], SITES[7]].map(|s| regenerated(s, &sampler, g));
    assert_ne!(a.hex, b.hex);
    let (mut l, mut r) = (a.direction, b.direction);
    for _ in 0..24 {
        let m = (l + r).normalize();
        if g.hex_at(m) == a.hex {
            l = m;
        } else {
            r = m;
        }
    }
    assert_eq!((g.hex_at(l), g.hex_at(r)), (a.hex, b.hex));
    let ws = [l, r].map(|d| v.sample_full(g, d).unwrap().biome);
    for w in ws {
        assert!(w.weight(Biome::Conifer) > 0.25 && w.weight(Biome::Mountain) > 0.25);
    }
    let distance = l.distance(r) * g.radius();
    let l1: f64 = ws[0]
        .weights
        .iter()
        .zip(ws[1].weights)
        .map(|(a, b)| (a - b).abs())
        .sum();
    assert!(
        distance > 0. && distance < 1e-6 && l1 < 1e-5,
        "edge {distance}m: {l1}"
    );
    ws
}
// One actual mixed hex edge for each dominant biome. Two probes are 0.1 mm
// apart in world space but demonstrably owned by different neighboring fields.
// Only collect until six have been found; this is not a planet benchmark.
fn regional_edges(w: &World) -> Vec<(DVec3, crate::planet::biomes::BiomeWeights)> {
    let g = w.resource::<PlanetGrid>();
    let v = w.resource::<IceWorld>().volume().unwrap();
    let mut found = BTreeSet::new();
    let mut out = Vec::new();
    for a in g.ids() {
        for &b in g.neighbors(a) {
            if a >= b {
                continue;
            }
            let (ca, cb) = (g.center(a), g.center(b));
            let mid = (ca + cb).normalize();
            let weights = v.biome.weights(&v.relief.sample(mid).unwrap());
            let dominant = weights.dominant();
            if found.contains(&dominant)
                || weights.weights.iter().filter(|x| **x > 0.05).count() < 2
            {
                continue;
            }
            let side = (cb - ca).normalize() * (0.00005 / g.radius());
            let [l, r] = [(mid - side).normalize(), (mid + side).normalize()];
            if (g.hex_at(l), g.hex_at(r)) != (a, b) {
                continue;
            }
            let [left, right] = [l, r].map(|d| v.sample_full(g, d).unwrap().biome);
            let jump: f64 = left
                .weights
                .iter()
                .zip(right.weights)
                .map(|(x, y)| (x - y).abs())
                .sum();
            assert!(
                jump < 0.001,
                "{dominant:?} edge {a:?}/{b:?} jumps {jump} across 0.1mm"
            );
            found.insert(dominant);
            out.extend([(l, left), (r, right)]);
        }
        if found.len() == Biome::ALL.len() {
            break;
        }
    }
    assert_eq!(
        found,
        BTreeSet::from(Biome::ALL),
        "missing genuinely mixed region"
    );
    out
}
fn same_edges(w: &World, edges: &[(DVec3, crate::planet::biomes::BiomeWeights)]) {
    let g = w.resource::<PlanetGrid>();
    let v = w.resource::<IceWorld>().volume().unwrap();
    for (d, expected) in edges {
        assert_eq!(&v.sample_full(g, *d).unwrap().biome, expected);
    }
}

fn seeded_host() -> App {
    let mut host = headless();
    // Use public UI/plugin APIs. Host(0) binds an ephemeral port; replace its
    // random round by the known native seed before any guest has connected.
    request(&mut host, NetRequest::Host { port: 0 });
    assert_eq!(*host.world().resource::<NetStatus>(), NetStatus::Waiting);
    let (values, settings) =
        Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
    let profile = settings
        .unwrap()
        .freeze(WorldSeed(42), &values.welt)
        .unwrap();
    begin_volume_session(
        host.world_mut(),
        Role::Host,
        PlayerId::HOST,
        values,
        profile,
    )
    .unwrap();
    host.world_mut()
        .resource_mut::<Inventory>()
        .tools
        .insert("atem".into());
    let spawn = crate::game::home_base::spawn_for(host.world(), PlayerId::HOST);
    host.world_mut()
        .resource_mut::<Players>()
        .join(PlayerId::HOST, spawn);
    host
}

#[test]
fn e107_six_native_regions_and_ecotone_survive_host_guest_delta_and_fresh_rejoin() {
    let mut host = seeded_host();
    let mut guest = join(&mut host);
    assert!(records(guest.world()).is_empty());
    let epoch = guest.world().resource::<SnapshotEpoch>().0;
    clear_sites(host.world_mut());
    let tick = host
        .world()
        .resource::<IceWorld>()
        .volume()
        .unwrap()
        .simulation_tick;
    pump_until(
        &mut host,
        &mut guest,
        "real terrain delta not installed",
        |_, g| g.resource::<IceWorld>().volume().unwrap().simulation_tick == tick,
    );
    assert_eq!(
        guest.world().resource::<SnapshotEpoch>().0,
        epoch,
        "a fallback snapshot masked a broken live delta"
    );
    let edges = regional_edges(host.world());
    same_edges(guest.world(), &edges);
    let truth = expected(host.world());
    let blend = ecotone(host.world());
    assert_eq!(expected(guest.world()), truth);
    assert_eq!(ecotone(guest.world()), blend);
    request(&mut guest, NetRequest::Leave);
    pump_until(
        &mut host,
        &mut guest,
        "host did not acknowledge disconnect",
        |h, _| *h.resource::<NetStatus>() == NetStatus::Waiting,
    );
    drop(guest);
    let rejoined = join(&mut host);
    same_edges(rejoined.world(), &edges);
    assert_eq!(expected(rejoined.world()), truth);
    assert_eq!(ecotone(rejoined.world()), blend);
    println!(
        "E107: 6 native biomes + 2 native ecotone IDs; {} real released objects / {} stable groups equal after delta + fresh guest rejoin.",
        truth.values().map(BTreeMap::len).sum::<usize>(),
        truth.len()
    );
}

/// Same two actual archived models: no proxy entity, fake seed, edited depth,
/// or hand-injected candidate. Partial removal is one small confirmed E97
/// raster hit per real root; release later uses the ordinary full clearing.
#[test]
fn e227_real_birch_and_rock_frozen_thinned_released_and_rejoined() {
    use crate::planet::regrowth::ReviewGrowthSite;
    use crate::planet::{excavation::melt_cell, patch};
    let mut host = seeded_host();
    let mut peer = join(&mut host);
    let epoch = peer.world().resource::<SnapshotEpoch>().0;
    let manifest =
        NatureManifest::parse(include_str!("../../assets/nature/manifest.toml")).unwrap();
    let sites = [SITES[6], SITES[7]];
    let anchors = [
        DVec3::new(402.39000552662384, 1723.3990306578335, 939.6234793595262),
        DVec3::new(405.9529280500445, 1720.5526031103816, 942.6271052646626),
    ];
    let inspect = |world: &World, wanted: Option<GrowthStage>| {
        let grid = world.resource::<PlanetGrid>();
        let v = world.resource::<IceWorld>().volume().unwrap();
        let sampler = sampler(v, grid);
        let zones = ExclusionZones::default();
        let mut eval =
            RegrowthEvaluator::new(grid, v, Some(world.resource::<HomeBase>()), &sampler);
        std::array::from_fn::<_, 2, _>(|i| {
            let site = sites[i];
            let c = regenerated(site, &sampler, grid);
            let weights = v.biome.weights(&v.relief.sample(c.direction).unwrap());
            let region = weights.choose(c.selector);
            let h = v.biome.habitat(&weights);
            let habitat = Habitat {
                weights: h.kinds,
                density: h.density,
                clear_radius_m: manifest.habitat_radii(region, c.selector),
                heights_m: std::array::from_fn(|k| {
                    manifest.variant(k, region, c.selector).height_m
                }),
            };
            let frozen: ReviewGrowthSite = eval.review_site(c, habitat, &zones).unwrap().unwrap();
            let model = manifest.variant(frozen.kind.index(), region, c.selector);
            assert_eq!(model.key, site.5);
            assert!(anchors[i].distance(frozen.ground_pos) < 1e-8);
            let view = view_candidate(v, &v.biome, &manifest, &mut eval, c, &zones).unwrap();
            assert_eq!(view.as_ref().map(|r| r.growth.stage), wanted);
            if let Some(record) = view {
                let t = NatureTint::from_record(&record, &manifest);
                assert_eq!(
                    (t.id, t.kind, t.ground_pos, t.ground_normal, t.yaw_rad),
                    (
                        c.id,
                        frozen.kind,
                        frozen.ground_pos,
                        frozen.normal,
                        frozen.yaw_rad
                    )
                );
                assert_eq!(t.model_height_m, frozen.model_height_m);
                assert_eq!(
                    t.footprint_radius_m,
                    model.footprint_radius_m * frozen.scale
                );
                assert_eq!(
                    record.growth.visible(sampler.settings(), &zones),
                    wanted == Some(GrowthStage::Released)
                );
            }
            // Same complete placement/actual model even before any GLB is streamed.
            (
                c.id,
                model.key.clone(),
                frozen.ground_pos,
                frozen.normal,
                frozen.yaw_rad,
                frozen.scale,
            )
        })
    };
    let frozen = inspect(host.world(), None);
    assert_eq!(inspect(peer.world(), None), frozen);
    host.world_mut().increment_change_tick();
    host.world_mut()
        .resource_scope(|w, mut ice: Mut<IceWorld>| {
            w.resource_scope(|w, mut ledger: Mut<Ledger>| {
                let grid = w.resource::<PlanetGrid>();
                let v = ice.volume_mut().unwrap();
                let sampler = sampler(v, grid);
                for site in sites {
                    let c = regenerated(site, &sampler, grid);
                    let baseline = v.strata.baseline(grid, &v.relief);
                    let col = v
                        .excavation
                        .sample_at(grid, &baseline, c.direction)
                        .unwrap();
                    let area =
                        grid.area_m2(c.hex) / patch::Rows::of_hex(grid, c.hex).cells() as f64;
                    let rules = v.rules.for_cell_area(area).unwrap();
                    let target = col
                        .baseline
                        .total_depth_mm()
                        .checked_sub(250)
                        .expect("native site thicker than 25cm");
                    // Binary search only computes test dose. The deposit and all
                    // state changes still go through normal rasterizing process().
                    let (mut lo, mut hi) = (0u64, 1_000_000_000u64);
                    while lo < hi {
                        let mid = lo + (hi - lo) / 2;
                        let result =
                            melt_cell(&col.baseline, col.cell, ToolFamily::Plasma, mid, &rules)
                                .unwrap();
                        if result.next.removed_mm >= target {
                            hi = mid
                        } else {
                            lo = mid + 1
                        }
                    }
                    let gx = i32::from(col.key.x) * 64 + i32::from(col.x);
                    let gy = i32::from(col.key.y) * 64 + i32::from(col.y);
                    let center = grid.from_local(c.hex, patch::cell_center(gx, gy));
                    let thermal = ThermalHit {
                        family: ToolFamily::Plasma,
                        energy_uj: lo,
                    };
                    let (_, r) = v
                        .process(
                            grid,
                            w.resource::<Balancing>(),
                            &mut ledger,
                            &[VolumeHit {
                                surface: SurfaceHit {
                                    cause: Cause::Player(PlayerId::HOST),
                                    shape: HitShape::Disc {
                                        center,
                                        radius_m: patch::CELL_M * 0.4,
                                    },
                                    max_area_m2: None,
                                    thermal: Some(thermal),
                                },
                                thermal,
                            }],
                        )
                        .unwrap();
                    assert!(r.is_some());
                    let under = v.sample(grid, c.direction).unwrap();
                    assert!(
                        (under.remaining_m - 0.250).abs() < 0.002 && under.removed_m > 0.,
                        "{under:?}"
                    );
                    assert!(under.remaining_m > v.profile.strata.bewuchs.toenung_rest_m);
                }
            })
        });
    let tick = host
        .world()
        .resource::<IceWorld>()
        .volume()
        .unwrap()
        .simulation_tick;
    pump_until(
        &mut host,
        &mut peer,
        "E227 partial hit replicated",
        |_, g| g.resource::<IceWorld>().volume().unwrap().simulation_tick == tick,
    );
    assert_eq!(inspect(host.world(), Some(GrowthStage::Tint)), frozen);
    assert_eq!(inspect(peer.world(), Some(GrowthStage::Tint)), frozen);
    assert_eq!(peer.world().resource::<SnapshotEpoch>().0, epoch);
    request(&mut peer, NetRequest::Leave);
    pump_until(&mut host, &mut peer, "E227 peer disconnected", |h, _| {
        *h.resource::<NetStatus>() == NetStatus::Waiting
    });
    drop(peer);
    let mut fresh = join(&mut host);
    assert_eq!(inspect(fresh.world(), Some(GrowthStage::Tint)), frozen);
    clear_sites(host.world_mut());
    let tick = host
        .world()
        .resource::<IceWorld>()
        .volume()
        .unwrap()
        .simulation_tick;
    pump_until(
        &mut host,
        &mut fresh,
        "E227 broad release replicated",
        |_, g| g.resource::<IceWorld>().volume().unwrap().simulation_tick == tick,
    );
    assert_eq!(inspect(host.world(), Some(GrowthStage::Released)), frozen);
    assert_eq!(inspect(fresh.world(), Some(GrowthStage::Released)), frozen);
}
