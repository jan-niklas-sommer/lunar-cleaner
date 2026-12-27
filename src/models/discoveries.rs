//! E200: original, anchored discovery presentation. Geometry/rewards/interaction
//! authority remains E199/E97 and the game recovery transaction. This layer never
//! modifies depth, journal, ledger, RNG, save or progression.
use crate::{
    models::registry::ModelSlot,
    planet::{
        discoveries::{
            DiscoveryArt, DiscoveryFamily, DiscoveryId, DiscoveryJournal, DiscoverySite,
            FamilySpec, ReservedDisk, RevealStage,
        },
        grid::PlanetGrid,
        volume_round::VolumeRound,
    },
    world_origin::{AbsolutePosition, WorldOrigin, render_translation},
};
use bevy::{math::DVec3, prelude::*};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecoveryMotion {
    BrushSpiral,
    ArchaeologySweep,
    QuietObservation,
    ChestHoist,
    WreckSalvage,
    DataDownload,
    AlienResonance,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RewardCategory {
    LiveryCosmetic,
    ResearchFind,
    Treasure,
}
/// Category metadata only. Values, eligibility, actual completion and grants
/// are owned by the authoritative game transaction; no mandatory tech unlock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiscoveryAssetSpec {
    pub family: DiscoveryFamily,
    pub model: &'static str,
    pub mask: &'static str,
    pub footprint_radius_m: f64,
    pub model_height_m: f64,
    pub recovery: RecoveryMotion,
    pub reward: RewardCategory,
    pub motion_duration_s: f32,
}
macro_rules! asset {
    ($family:ident,$file:literal,$radius:expr,$height:expr,$motion:ident,$reward:ident,$duration:expr) => {
        DiscoveryAssetSpec {
            family: DiscoveryFamily::$family,
            model: concat!("models/discoveries/", $file, ".glb"),
            mask: concat!("models/discoveries/", $file, "_silhouette.png"),
            footprint_radius_m: $radius,
            model_height_m: $height,
            recovery: RecoveryMotion::$motion,
            reward: RewardCategory::$reward,
            motion_duration_s: $duration,
        }
    };
}
/// Measured padded upper bounds from the canonical authored GLBs, not gameplay
/// rarity/burial values. Keep these frozen for a newly generated E199 world.
pub const DISCOVERY_ASSETS: [DiscoveryAssetSpec; 7] = [
    asset!(Fossil, "fossil", 0.90, 0.35, BrushSpiral, ResearchFind, 2.4),
    asset!(
        Dinosaur,
        "dinosaur",
        1.85,
        0.95,
        ArchaeologySweep,
        ResearchFind,
        3.8
    ),
    asset!(
        GiantCreature,
        "giant_creature",
        2.15,
        1.35,
        QuietObservation,
        LiveryCosmetic,
        4.0
    ),
    asset!(Treasure, "treasure", 0.70, 0.70, ChestHoist, Treasure, 2.6),
    asset!(Wreck, "wreck", 1.80, 1.30, WreckSalvage, Treasure, 3.2),
    asset!(
        ResearchStation,
        "research_station",
        1.60,
        1.55,
        DataDownload,
        ResearchFind,
        3.2
    ),
    asset!(
        AlienTechnology,
        "alien_technology",
        0.90,
        1.30,
        AlienResonance,
        LiveryCosmetic,
        3.6
    ),
];
pub fn asset_spec(family: DiscoveryFamily) -> &'static DiscoveryAssetSpec {
    &DISCOVERY_ASSETS[family as usize]
}
impl DiscoveryAssetSpec {
    pub fn model_slot(self) -> ModelSlot {
        ModelSlot::new(self.family.key(), self.model)
    }
    /// Call BEFORE the E199 layout is frozen. Existing saved specs must not be
    /// resized and re-signed behind the host's back.
    pub fn set_new_world_geometry(self, spec: &mut FamilySpec) -> Result<(), String> {
        if spec.family != self.family {
            return Err("E200 wrong discovery family".into());
        }
        spec.footprint_radius_m = self.footprint_radius_m;
        spec.model_height_m = self.model_height_m;
        Ok(())
    }
}
/// `verified` is supplied by caller after actual drawable registry import and
/// Ground-anchor validation. The manifest alone is not native approval.
pub fn install_verified(
    art: &mut DiscoveryArt,
    verified: &BTreeSet<DiscoveryFamily>,
) -> Result<(), String> {
    for &family in verified {
        art.install_approved(family, asset_spec(family).model_slot())?;
    }
    Ok(())
}

/// The exact same ground, normal, yaw and bounds drive both actual GLB and
/// E227 sub-ice proxy. Never independently offset a silhouette or rescale an
/// old-layout model until it appears to fit; that would falsify clearance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiscoveryPlacement {
    pub id: DiscoveryId,
    pub ground: DVec3,
    pub normal: DVec3,
    pub rotation: Quat,
    pub radius_m: f64,
    pub height_m: f64,
}
impl DiscoveryPlacement {
    pub fn at(site: &DiscoverySite) -> Result<Self, String> {
        let spec = asset_spec(site.id.family);
        if !site.ground_pos.is_finite()
            || !site.direction.is_finite()
            || !site.normal.is_finite()
            || (site.direction.length_squared() - 1.).abs() > 1e-8
            || (site.normal.length_squared() - 1.).abs() > 1e-8
            || !site.yaw_rad.is_finite()
            || !site.footprint_radius_m.is_finite()
            || !site.height_m.is_finite()
            || site.footprint_radius_m + 1e-9 < spec.footprint_radius_m
            || site.height_m + 1e-9 < spec.model_height_m
        {
            return Err(format!(
                "E200 invalid or too small frozen {} model envelope",
                site.id.family.key()
            ));
        }
        let rotation = Quat::from_rotation_arc(Vec3::Y, site.normal.as_vec3())
            * Quat::from_rotation_y(site.yaw_rad as f32);
        if !rotation.is_finite() {
            return Err("E200 invalid rotation".into());
        }
        Ok(Self {
            id: site.id,
            ground: site.ground_pos,
            normal: site.normal,
            rotation,
            radius_m: spec.footprint_radius_m,
            height_m: spec.model_height_m,
        })
    }
    pub fn transform(
        self,
        origin: WorldOrigin,
        offset_m: f32,
    ) -> Result<(AbsolutePosition, Transform), String> {
        if !origin.0.is_finite() || !offset_m.is_finite() || !(0. ..=0.25).contains(&offset_m) {
            return Err("E200 invalid presentation offset".into());
        }
        let absolute = self.ground + self.normal * f64::from(offset_m);
        Ok((
            AbsolutePosition(absolute),
            Transform::from_translation(render_translation(absolute, origin.0))
                .with_rotation(self.rotation),
        ))
    }
}

/// External host/confirmed recovery snapshot; no local clock starts or commits
/// recovery. A cancellation removes only cosmetic animation, never the find.
/// `discovery_seq` must identify the actual E199 journal entry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RecoveryState {
    Idle,
    Active {
        discovery_seq: u64,
        attempt: u64,
        elapsed_s: f32,
    },
    Aborted {
        discovery_seq: u64,
        attempt: u64,
    },
    Recovered {
        discovery_seq: u64,
        receipt: u64,
    },
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RecoveryFrame {
    pub style: RecoveryMotion,
    /// 0..1, normalized to the actual visual cue duration; repeated sampling is
    /// pure, including playback/rejoin. Reaching 1 does NOT complete recovery.
    pub progress: f32,
    pub sweep: f32,
    pub pulse: f32,
    pub offset_m: f32,
    pub recovered: bool,
    pub model_present: bool,
}
impl RecoveryFrame {
    fn grounded(s: &DiscoveryAssetSpec) -> Self {
        Self {
            style: s.recovery,
            progress: 0.,
            sweep: 0.,
            pulse: 0.,
            offset_m: 0.,
            recovered: false,
            model_present: true,
        }
    }
    pub fn sample(
        spec: &DiscoveryAssetSpec,
        seq: u64,
        state: RecoveryState,
    ) -> Result<Self, String> {
        let mut frame = Self::grounded(spec);
        match state {
            RecoveryState::Idle => {}
            RecoveryState::Aborted {
                discovery_seq,
                attempt,
            } if discovery_seq == seq && attempt > 0 => {}
            RecoveryState::Active {
                discovery_seq,
                attempt,
                elapsed_s,
            } if discovery_seq == seq
                && attempt > 0
                && elapsed_s.is_finite()
                && elapsed_s >= 0. =>
            {
                let p = (elapsed_s / spec.motion_duration_s).clamp(0., 1.);
                frame.progress = p;
                frame.sweep = p;
                frame.pulse = match spec.recovery {
                    RecoveryMotion::BrushSpiral => {
                        (p * 4. * std::f32::consts::PI).sin().abs() * 0.43
                    }
                    RecoveryMotion::ArchaeologySweep => {
                        (p * 2. * std::f32::consts::PI).sin().abs() * 0.55
                    }
                    RecoveryMotion::QuietObservation => (p * std::f32::consts::PI).sin() * 0.35,
                    RecoveryMotion::ChestHoist => p * (1. - p) * 3.2,
                    RecoveryMotion::WreckSalvage => {
                        (p * 3. * std::f32::consts::PI).sin().abs() * 0.62
                    }
                    RecoveryMotion::DataDownload => {
                        (p * 5. * std::f32::consts::PI).sin().abs() * 0.7
                    }
                    RecoveryMotion::AlienResonance => {
                        (p * 2. * std::f32::consts::PI).sin().powi(2) * 0.9
                    }
                };
                // No positional animation for grounded archaeological assets,
                // survey station, or the sleeping animal. Transportable small
                // articles can rise vertically within the fully thawed disk.
                frame.offset_m = match spec.recovery {
                    RecoveryMotion::ChestHoist => (p * std::f32::consts::PI).sin().max(0.) * 0.18,
                    RecoveryMotion::WreckSalvage => (p * std::f32::consts::PI).sin().max(0.) * 0.12,
                    RecoveryMotion::AlienResonance => {
                        (p * std::f32::consts::PI).sin().max(0.) * 0.10
                    }
                    _ => 0.,
                };
            }
            RecoveryState::Recovered {
                discovery_seq,
                receipt,
            } if discovery_seq == seq && receipt > 0 => {
                frame.progress = 1.;
                frame.sweep = 1.;
                frame.recovered = true;
                // In-situ observation/scan leaves its distinctive archaeological
                // object in the world. Small salvage is absent only when the
                // actual confirmed recovery receipt says complete.
                frame.model_present = !matches!(
                    spec.recovery,
                    RecoveryMotion::ChestHoist
                        | RecoveryMotion::WreckSalvage
                        | RecoveryMotion::AlienResonance
                );
            }
            _ => return Err("E200 stale or invalid recovery presentation state".into()),
        }
        Ok(frame)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiscoveryProxy {
    pub placement: DiscoveryPlacement,
    pub mask: &'static str,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DiscoveryPresentation {
    Hidden,
    /// E227 adapter must interpret this as a bounded under-ice projection,
    /// not a translucent duplicated GLB or surface decal.
    UnderIce(DiscoveryProxy),
    Exposed {
        placement: DiscoveryPlacement,
        model: ModelSlot,
        frame: RecoveryFrame,
    },
    /// Actual confirmed receipt and removal of transportable model.
    Recovered,
}
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiscoveryVisualRoot(pub DiscoveryId);
impl DiscoveryPresentation {
    /// Runtime adapter: create/upsert ONE entity keyed by `DiscoveryVisualRoot`
    /// with the normal shared ModelRegistry. Hidden/proxy/recovered produce no
    /// solid entity; caller despawns previous root atomically, never spawns two.
    pub fn model_bundle(
        self,
        origin: WorldOrigin,
    ) -> Result<Option<(DiscoveryVisualRoot, AbsolutePosition, Transform, ModelSlot)>, String> {
        match self {
            Self::Exposed {
                placement,
                model,
                frame,
            } if frame.model_present => {
                let (absolute, tx) = placement.transform(origin, frame.offset_m)?;
                Ok(Some((
                    DiscoveryVisualRoot(placement.id),
                    absolute,
                    tx,
                    model,
                )))
            }
            _ => Ok(None),
        }
    }
}
/// Single presentation result follows actual E199 depth and confirmed journal,
/// checks all occupancy and actual approved model, and chooses exactly one
/// visual mode. No duplicated discovery, collider, award, or independent thaw.
pub fn presentation(
    site: &DiscoverySite,
    round: &VolumeRound,
    grid: &PlanetGrid,
    journal: &DiscoveryJournal,
    art: &DiscoveryArt,
    occupied: &[ReservedDisk],
    eye: DVec3,
    near_m: f64,
    recovery: RecoveryState,
) -> Result<DiscoveryPresentation, String> {
    let placement = DiscoveryPlacement::at(site)?;
    let spec = asset_spec(site.id.family);
    match site.stage(round, grid)? {
        RevealStage::Buried => Ok(DiscoveryPresentation::Hidden),
        RevealStage::Thin => {
            if site.outline_at(round, grid, eye, near_m)? {
                Ok(DiscoveryPresentation::UnderIce(DiscoveryProxy {
                    placement,
                    mask: spec.mask,
                }))
            } else {
                Ok(DiscoveryPresentation::Hidden)
            }
        }
        RevealStage::Exposed => {
            let Some(entry) = journal.entries().find(|e| e.id == site.id) else {
                return Ok(DiscoveryPresentation::Hidden);
            };
            let frame = RecoveryFrame::sample(spec, entry.confirmed_seq, recovery)?;
            if !frame.model_present {
                return Ok(DiscoveryPresentation::Recovered);
            }
            if !site.display_full(round, grid, occupied)? {
                return Ok(DiscoveryPresentation::Hidden);
            }
            let Some(model) = art.model(site.id.family) else {
                return Ok(DiscoveryPresentation::Hidden);
            };
            if model.path != spec.model || model.key != spec.family.key() {
                return Err("E200 wrong approved asset".into());
            }
            Ok(DiscoveryPresentation::Exposed {
                placement,
                model,
                frame,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::{Balancing, strata::WorldSeed},
        game::home_base::HomeBase,
        planet::discoveries::{DiscoveryConfig, DiscoveryLayout},
    };
    #[test]
    fn e200_real_fossil_thaw_cutover_and_abort_follow_confirmed_e199() {
        use crate::{
            balancing::strata::ToolFamily,
            economy::ledger::Ledger,
            planet::{
                excavation::{VolumeHit, melt_cell},
                patch::{self, CELL_M, Rows},
            },
            session::{
                Role,
                types::{Cause, HitShape, PlayerId, SurfaceHit},
            },
            tools::thermal::ThermalHit,
        };
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut round = VolumeRound::new(profile, &grid, &home).unwrap();
        let config = DiscoveryConfig {
            min_gap_m: 4.,
            attempts_per_family: 4096,
            family: DISCOVERY_ASSETS
                .iter()
                .map(|a| FamilySpec {
                    family: a.family,
                    count: if a.family == DiscoveryFamily::Fossil {
                        1
                    } else {
                        0
                    },
                    footprint_radius_m: a.footprint_radius_m,
                    model_height_m: a.model_height_m,
                    burial_cover_m: 2.5,
                    outline_cover_m: 0.8,
                    biomes: [true; 6],
                    min_biome_weight: 0.12,
                    max_slope_deg: 35.,
                    bed_tolerance_m: 0.4,
                    dry_bed: true,
                    scanner_min_level: 2,
                })
                .collect(),
        };
        let layout = DiscoveryLayout::generate(&round, &grid, &home, config, &[]).unwrap();
        let site = layout.sites().next().unwrap();
        let eye = site.ground_pos + site.normal * (site.height_m + 1.);
        let mut journal = DiscoveryJournal::new(&layout);
        let mut art = DiscoveryArt::default();
        // CPU contract fixture only; real drawable registry approval remains required.
        install_verified(&mut art, &BTreeSet::from([site.id.family])).unwrap();
        let mut ledger = Ledger::default();
        let hit = |center, radius_m, energy_uj| {
            let thermal = ThermalHit {
                family: ToolFamily::GasMachine,
                energy_uj,
            };
            VolumeHit {
                surface: SurfaceHit {
                    cause: Cause::Player(PlayerId::HOST),
                    shape: HitShape::Disc { center, radius_m },
                    thermal: Some(thermal),
                    max_area_m2: None,
                },
                thermal,
            }
        };
        let thin = {
            let baseline = round.strata.baseline(&grid, &round.relief);
            let col = round
                .excavation
                .sample_at(&grid, &baseline, site.direction)
                .unwrap();
            let area = grid.area_m2(col.key.hex) / Rows::of_hex(&grid, col.key.hex).cells() as f64;
            let rules = round.rules.for_cell_area(area).unwrap();
            let (mut lo, mut hi) = (0u64, 1_000_000_000u64);
            while lo < hi {
                let m = lo + (hi - lo) / 2;
                let c =
                    melt_cell(&col.baseline, col.cell, ToolFamily::GasMachine, m, &rules).unwrap();
                if col.baseline.remaining_mm(c.next) <= 250 {
                    hi = m
                } else {
                    lo = m + 1
                }
            }
            let gx = i32::from(col.key.x) * 64 + i32::from(col.x);
            let gy = i32::from(col.key.y) * 64 + i32::from(col.y);
            hit(
                grid.from_local(col.key.hex, patch::cell_center(gx, gy)),
                CELL_M * 0.4,
                lo,
            )
        };
        let (report, receipt) = round.process(&grid, &values, &mut ledger, &[thin]).unwrap();
        let receipt = receipt.unwrap();
        assert!(
            journal
                .observe_confirmed(Role::Host, &layout, &round, &grid, &report, &receipt)
                .unwrap()
                .is_empty()
        );
        let proxy = presentation(
            site,
            &round,
            &grid,
            &journal,
            &art,
            &[],
            eye,
            6.,
            RecoveryState::Idle,
        )
        .unwrap();
        assert!(matches!(proxy, DiscoveryPresentation::UnderIce(_)));
        assert!(
            proxy
                .model_bundle(WorldOrigin::default())
                .unwrap()
                .is_none()
        );
        assert_eq!(
            presentation(
                site,
                &round,
                &grid,
                &journal,
                &art,
                &[],
                -eye,
                6.,
                RecoveryState::Idle
            )
            .unwrap(),
            DiscoveryPresentation::Hidden
        );
        let (report, receipt) = round
            .process(
                &grid,
                &values,
                &mut ledger,
                &[hit(
                    site.direction,
                    site.footprint_ref_m + 0.25,
                    500_000_000_000,
                )],
            )
            .unwrap();
        let receipt = receipt.unwrap();
        let entries = journal
            .observe_confirmed(Role::Host, &layout, &round, &grid, &report, &receipt)
            .unwrap();
        assert_eq!(entries.len(), 1);
        let seq = entries[0].confirmed_seq;
        let vis = || {
            presentation(
                site,
                &round,
                &grid,
                &journal,
                &art,
                &[],
                eye,
                6.,
                RecoveryState::Idle,
            )
            .unwrap()
        };
        assert!(matches!(vis(), DiscoveryPresentation::Exposed { .. }));
        let (id, position, _, slot) = vis().model_bundle(WorldOrigin::default()).unwrap().unwrap();
        assert_eq!(id.0, site.id);
        assert_eq!(position.0, site.ground_pos);
        assert_eq!(slot.path, asset_spec(site.id.family).model);
        assert_eq!(
            presentation(
                site,
                &round,
                &grid,
                &journal,
                &art,
                &[ReservedDisk {
                    direction: site.direction,
                    radius_ref_m: 0.8
                }],
                eye,
                6.,
                RecoveryState::Idle
            )
            .unwrap(),
            DiscoveryPresentation::Hidden
        );
        let snap = journal.snapshot();
        let active = presentation(
            site,
            &round,
            &grid,
            &journal,
            &art,
            &[],
            eye,
            6.,
            RecoveryState::Active {
                discovery_seq: seq,
                attempt: 7,
                elapsed_s: 1.0,
            },
        )
        .unwrap();
        assert!(matches!(
            active,
            DiscoveryPresentation::Exposed {
                frame: RecoveryFrame {
                    recovered: false,
                    ..
                },
                ..
            }
        ));
        let aborted = presentation(
            site,
            &round,
            &grid,
            &journal,
            &art,
            &[],
            eye,
            6.,
            RecoveryState::Aborted {
                discovery_seq: seq,
                attempt: 7,
            },
        )
        .unwrap();
        assert_eq!(aborted, vis());
        assert_eq!(snap, journal.snapshot());
        assert_eq!(round.accounting.last_seq(), Some(seq));
        println!(
            "E200 actual E97 fossil {:?}, Buried -> near-only Thin proxy -> confirmed full GLB bundle; abort unchanged",
            site.id
        );
    }
    #[test]
    fn e200_actual_envelopes_use_actual_ground_and_distinct_canonical_assets() {
        let (values, settings) =
            Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        let profile = settings
            .unwrap()
            .freeze(WorldSeed(42), &values.welt)
            .unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let round = VolumeRound::new(profile, &grid, &home).unwrap();
        let config = DiscoveryConfig {
            min_gap_m: 4.,
            attempts_per_family: 4096,
            family: DISCOVERY_ASSETS
                .iter()
                .map(|a| FamilySpec {
                    family: a.family,
                    count: 1,
                    footprint_radius_m: a.footprint_radius_m,
                    model_height_m: a.model_height_m,
                    burial_cover_m: 2.5,
                    outline_cover_m: 0.8,
                    biomes: [true; 6],
                    min_biome_weight: 0.12,
                    max_slope_deg: 35.,
                    bed_tolerance_m: 0.40,
                    dry_bed: true,
                    scanner_min_level: 2,
                })
                .collect(),
        };
        let layout = DiscoveryLayout::generate(&round, &grid, &home, config, &[]).unwrap();
        let journal = DiscoveryJournal::new(&layout);
        let art = DiscoveryArt::default();
        assert_eq!(layout.sites().count(), 7);
        let mut paths = BTreeSet::new();
        for site in layout.sites() {
            let a = asset_spec(site.id.family);
            assert!(paths.insert(a.model));
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
            let glb = std::fs::read(root.join(a.model)).unwrap();
            assert_eq!(&glb[..4], b"glTF");
            let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
            let json = std::str::from_utf8(&glb[20..20 + json_len]).unwrap();
            assert!(json.contains("\"name\":\"Ground\"") || json.contains("\"name\": \"Ground\""));
            assert_eq!(
                &std::fs::read(root.join(a.mask)).unwrap()[..8],
                b"\x89PNG\r\n\x1a\n"
            );
            let p = DiscoveryPlacement::at(site).unwrap();
            let origin = WorldOrigin(site.ground_pos + site.normal * 3.);
            let (absolute, tx) = p.transform(origin, 0.).unwrap();
            assert_eq!(absolute.0, site.ground_pos);
            assert!((tx.rotation * Vec3::Y - site.normal.as_vec3()).length() < 1e-5);
            assert!((tx.translation + site.normal.as_vec3() * 3.).length() < 1e-5);
            assert_eq!(
                presentation(
                    site,
                    &round,
                    &grid,
                    &journal,
                    &art,
                    &[],
                    site.ground_pos + site.normal * 3.,
                    6.,
                    RecoveryState::Idle
                )
                .unwrap(),
                DiscoveryPresentation::Hidden
            );
        }
    }
    #[test]
    fn e200_recovery_never_completes_on_time_repeated_cancel_or_wrong_receipt() {
        let mut motions = BTreeSet::new();
        let mut rewards = BTreeSet::new();
        for a in &DISCOVERY_ASSETS {
            assert!(motions.insert(a.recovery as u8));
            rewards.insert(a.reward as u8);
            let active = RecoveryState::Active {
                discovery_seq: 12,
                attempt: 7,
                elapsed_s: a.motion_duration_s * 0.5,
            };
            let frame = RecoveryFrame::sample(a, 12, active).unwrap();
            assert_eq!(frame, RecoveryFrame::sample(a, 12, active).unwrap());
            assert!(
                frame.model_present
                    && !frame.recovered
                    && frame.offset_m <= 0.25
                    && frame.pulse >= 0.
                    && frame.pulse <= 1.
            );
            let finished = RecoveryFrame::sample(
                a,
                12,
                RecoveryState::Active {
                    discovery_seq: 12,
                    attempt: 7,
                    elapsed_s: 1000.,
                },
            )
            .unwrap();
            assert!(finished.model_present && !finished.recovered);
            assert_eq!(
                RecoveryFrame::sample(
                    a,
                    12,
                    RecoveryState::Aborted {
                        discovery_seq: 12,
                        attempt: 7
                    }
                )
                .unwrap(),
                RecoveryFrame::sample(a, 12, RecoveryState::Idle).unwrap()
            );
            assert!(
                RecoveryFrame::sample(
                    a,
                    12,
                    RecoveryState::Recovered {
                        discovery_seq: 11,
                        receipt: 7
                    }
                )
                .is_err()
            );
            assert!(
                RecoveryFrame::sample(
                    a,
                    12,
                    RecoveryState::Recovered {
                        discovery_seq: 12,
                        receipt: 0
                    }
                )
                .is_err()
            );
            let recovered = RecoveryState::Recovered {
                discovery_seq: 12,
                receipt: 8,
            };
            let result = RecoveryFrame::sample(a, 12, recovered).unwrap();
            assert!(result.recovered);
            assert_eq!(result, RecoveryFrame::sample(a, 12, recovered).unwrap());
        }
        assert_eq!(rewards.len(), 3);
    }
}
