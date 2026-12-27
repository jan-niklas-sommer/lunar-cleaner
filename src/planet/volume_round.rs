//! One optional, host-authoritative volume mode inside the existing IceWorld.
//! Old rounds never allocate a depth store or use the new heat/economy path.
use super::{excavation::{ExcavationWorld, ThermalRules, VolumeHit, ExcavationReport}, grid::PlanetGrid,
    patch::PatchKey, relief::ReliefWorld, strata::StrataWorld};
use crate::{balancing::{Balancing, strata::{MaterialId, WorldProfile}},
    economy::{ledger::Ledger, volume::{VolumeAccounting, VolumeReceipt}}, game::home_base::HomeBase,
    session::types::HexId};
use bevy::math::DVec3;
use std::collections::BTreeSet;

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct VolumeSurfaceSample {
    pub ground_radius_m:f64,
    pub outer_radius_m:f64,
    pub remaining_m:f64,
    pub removed_m:f64,
    pub material:Option<MaterialId>,
    pub normal:DVec3,
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct FullSurfaceSample { pub surface: VolumeSurfaceSample, pub biome: super::biomes::BiomeWeights }
pub struct VolumeRound {
    pub profile:WorldProfile,
    pub relief:ReliefWorld,
    pub biome:super::biomes::BiomeSampler,
    pub strata:StrataWorld,
    pub excavation:ExcavationWorld,
    pub rules:ThermalRules,
    pub accounting:VolumeAccounting,
    pub geology_income:Option<crate::economy::geology_income::GeologyIncome>,
    /// 0-based authoritative tick, advanced only after the actual fixed Thaw phase.
    pub simulation_tick:u64,
    pub render_dirty:BTreeSet<PatchKey>,
    pub render_dirty_fields:BTreeSet<HexId>,
    pub regrowth_dirty_fields:BTreeSet<HexId>,
    pub net_dirty:BTreeSet<PatchKey>,
    pub net_dirty_fields:BTreeSet<HexId>,
}

impl VolumeRound {
    pub fn new(profile:WorldProfile,grid:&PlanetGrid,home:&HomeBase)->Result<Self,String> {
        profile.validate()?;
        let relief=ReliefWorld::new(&profile,grid,home)?;
        let biome=super::biomes::BiomeSampler::new(&profile,&profile.strata.biome)?;
        let strata=StrataWorld::new(&profile)?;
        let rules=ThermalRules::from_profile(&profile)?;
        let excavation=ExcavationWorld::new(profile.abschluss_prozent)?;
        Ok(Self{profile,relief,biome,strata,excavation,rules,accounting:VolumeAccounting::default(),geology_income:None,simulation_tick:0,
            render_dirty:BTreeSet::new(),render_dirty_fields:BTreeSet::new(),regrowth_dirty_fields:BTreeSet::new(),
            net_dirty:BTreeSet::new(),net_dirty_fields:BTreeSet::new()})
    }
    pub fn sample(&self,grid:&PlanetGrid,dir:DVec3)->Result<VolumeSurfaceSample,String>{
        let bed=self.relief.sample(dir).ok_or("Ungültige Reliefabfragerichtung")?;
        let baseline=self.strata.baseline(grid,&self.relief);
        let col=self.excavation.sample_at(grid,&baseline,dir)?;
        let remaining_m=col.remaining_m();
        Ok(VolumeSurfaceSample{ground_radius_m:bed.ground_radius_m,outer_radius_m:bed.ground_radius_m+remaining_m,
            remaining_m,removed_m:col.removed_m(),material:col.exposed(),normal:bed.normal})
    }
    /// Exact body-space surface and frozen climate together, for contextual UI and world queries.
    pub fn sample_full(&self,grid:&PlanetGrid,dir:DVec3)->Result<FullSurfaceSample,String>{
        let bed=self.relief.sample(dir).ok_or("Ungueltige Reliefabfragerichtung")?;
        Ok(FullSurfaceSample{surface:self.sample(grid,dir)?,biome:self.biome.weights(&bed)})
    }
    /// Hot-path radius sample without the expensive finite-difference normal.
    pub fn outer_radius(&self,grid:&PlanetGrid,dir:DVec3)->Option<f64>{
        let bed=self.relief.ground_radius(dir)?;
        let baseline=self.strata.baseline(grid,&self.relief);
        self.excavation.depth_at(grid,&baseline,dir).ok().map(|d|bed+d)
    }
    pub fn removed_m3(&self)->f64 {
        self.excavation.statistics().removed_m3.max(0.0)
    }
    pub fn field_removed_m3(&self,hex:HexId)->f64{
        self.excavation.field(hex).map_or(0.0, super::excavation::FieldLedger::removed_m3)
    }
    /// Not a volumetric percentage: weighted whole-field completion measure.
    /// No global denominator at startup. UI explicitly labels this field progress.
    pub fn field_progress_mean(&self,field_count:usize)->f64{
        if field_count==0{return 0.0;}
        self.excavation.statistics().field_progress_sum / field_count as f64
    }
    pub fn publish_dirty(&mut self,fields:impl IntoIterator<Item=HexId>){
        for key in self.excavation.depth_mut().take_dirty(){
            self.render_dirty.insert(key);self.net_dirty.insert(key);self.render_dirty_fields.insert(key.hex);self.regrowth_dirty_fields.insert(key.hex);self.net_dirty_fields.insert(key.hex);
        }
        for h in fields{self.render_dirty_fields.insert(h);self.regrowth_dirty_fields.insert(h);self.net_dirty_fields.insert(h);}
    }
    /// The transport gets independent queues; rendering cannot steal replication.
    pub fn mark_received(&mut self,keys:impl IntoIterator<Item=PatchKey>,fields:impl IntoIterator<Item=HexId>){
        for key in keys{self.render_dirty.insert(key);self.regrowth_dirty_fields.insert(key.hex);}for h in fields{self.render_dirty_fields.insert(h);self.regrowth_dirty_fields.insert(h);}
    }
    pub fn process(&mut self,grid:&PlanetGrid,values:&Balancing,ledger:&mut Ledger,hits:&[VolumeHit])
        ->Result<(ExcavationReport,Option<VolumeReceipt>),String>{
        self.process_with_research(grid,values,ledger,hits,None,None)
    }
    pub fn process_with_research(&mut self,grid:&PlanetGrid,values:&Balancing,ledger:&mut Ledger,hits:&[VolumeHit],
        frozen:Option<&crate::balancing::campaign::CampaignSettings>,research:Option<&crate::economy::research::ResearchState>)
        ->Result<(ExcavationReport,Option<VolumeReceipt>),String>{
        if hits.iter().any(|h|matches!(h.surface.cause,crate::session::types::Cause::Natural(_))){
            return Err("E202 ordinary volume offer cannot impersonate natural geology".into());
        }
        self.process_authoritative(grid,values,ledger,hits,frozen,research)
    }
    pub(crate) fn process_with_environment(&mut self,grid:&PlanetGrid,values:&Balancing,ledger:&mut Ledger,ordinary:&[VolumeHit],
        frozen:&crate::balancing::campaign::CampaignSettings,research:&crate::economy::research::ResearchState,
        runtime:&super::reaction_runtime::ReactionRuntime,role:crate::session::Role,epoch:u64)
        ->Result<(ExcavationReport,Option<VolumeReceipt>),String>{
        if ordinary.iter().any(|h|matches!(h.surface.cause,crate::session::types::Cause::Natural(_))){
            return Err("E202 raw input cannot offer a natural source".into());
        }
        let natural=runtime.authorized_pending_offers(role,epoch,self)?;
        if natural.is_empty(){return self.process_authoritative(grid,values,ledger,ordinary,Some(frozen),Some(research));}
        let mut offers=ordinary.to_vec();
        offers.extend(natural);
        self.process_authoritative(grid,values,ledger,&offers,Some(frozen),Some(research))
    }
    fn process_authoritative(&mut self,grid:&PlanetGrid,values:&Balancing,ledger:&mut Ledger,hits:&[VolumeHit],
        frozen:Option<&crate::balancing::campaign::CampaignSettings>,research:Option<&crate::economy::research::ResearchState>)
        ->Result<(ExcavationReport,Option<VolumeReceipt>),String>{
        match (frozen,research) {
            (None,None) if self.geology_income.is_none()=>{},
            (Some(f),Some(r))=>{r.confirmed_geology_rank(f)?;},
            _=>return Err("E128 active volume requires the matching frozen research authority".into()),
        }
        self.simulation_tick=self.simulation_tick.checked_add(1).ok_or("Simulationstick übergelaufen")?;
        let baseline=self.strata.baseline(grid,&self.relief);
        let accounting=&mut self.accounting;
        let geology=&mut self.geology_income;
        let profile=&self.profile;
        let seq=accounting.last_seq().unwrap_or(0).checked_add(1).ok_or("Volumenbeleg übergelaufen")?;
        let mut receipt=None;
        // E97 rolls back changed COW patches and ledgers if the atomic wallet
        // rejects any cumulative volume/bonus information.
        let report=self.excavation.apply_checked(grid,&baseline,&self.rules,hits,|report|{
            receipt=accounting.book_with_geology(ledger,seq,&report.deltas,values,profile,geology,frozen,research)?;
            Ok(())
        })?;
        self.publish_dirty(report.deltas.iter().map(|d|d.hex));
        Ok((report,receipt))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        balancing::strata::{ToolFamily, WorldSeed},
        session::{RoundInfo, types::{Cause, HitShape, PlayerId, StateBlob, SurfaceHit}},
        save::format_v4::{VolumeSave, SaveSnapshot, SavedWorld, encode_payload, decode_payload},
        tools::{thermal::ThermalHit, use_tool::travel},
    };

    fn hit(dir: DVec3, radius_m: f64, family: ToolFamily, energy_uj: u64) -> VolumeHit {
        let thermal = ThermalHit { family, energy_uj };
        VolumeHit {
            surface: SurfaceHit {
                cause: Cause::Player(PlayerId::HOST),
                shape: HitShape::Disc { center: dir, radius_m },
                thermal: Some(thermal),
                max_area_m2: None,
            },
            thermal,
        }
    }

    fn assert_volume_scan(round: &VolumeRound, grid: &PlanetGrid) {
        // The pre-E230 linear scan, independent of the derived tree.
        let direct = round.excavation.field_ledgers().map(|(_, f)| {
            f.removed_mm_cells.iter().sum::<u128>() as f64 * f.reference_cell_area_m2 / 1000.0
        }).sum::<f64>();
        let fraction = round.excavation.field_ledgers().map(|(_, f)| f.fraction_removed()).sum::<f64>();
        let completed = round.excavation.field_ledgers().filter(|(_, f)| f.completed).count();
        let count = round.excavation.field_ledgers().count();
        let rounding = f64::EPSILON * (count as f64 + f64::from(u32::BITS) + 2.0);
        assert!((round.removed_m3() - direct).abs() <= direct.abs() * rounding);
        let mean = fraction / grid.len() as f64;
        assert!((round.field_progress_mean(grid.len()) - mean).abs() <= mean.abs() * rounding);
        assert_eq!(round.field_progress_mean(0), 0.0);
        assert_eq!(round.excavation.completed_count(), completed);
        for (hex, field) in round.excavation.field_ledgers() {
            assert_eq!(round.field_removed_m3(hex).to_bits(),
                (field.removed_mm_cells.iter().sum::<u128>() as f64 * field.reference_cell_area_m2 / 1000.0).to_bits());
        }
    }

    #[test]
    fn e230_generated_volume_statistics_v4_payload_rebuild_and_delta() {
        generated_volume_v4_case(1);
    }

    #[test]
    fn e227_shell_real_v4_save_replay_and_absolute_replication() {
        generated_volume_v4_case(2);
    }

    #[test]
    fn e227_v3_real_v4_save_replay_and_absolute_replication() {
        generated_volume_v4_case(3);
    }

    fn generated_volume_v4_case(version: u32) {
        let shell = version != 1;
        // The same bounded real world shape/seed and thermal cuts as the
        // existing v4_echter_volumengraben_restwaerme_bonus_und_ladezyklus.
        let (mut values, strata) = Balancing::parse_with_strata(include_str!("../../assets/balancing.toml")).unwrap();
        values.welt.radius_m = 100.0;
        values.welt.hex_ziel_m2 = 25.0;
        let mut settings = strata.unwrap();
        if version == 2 {
            settings.generator_version = crate::balancing::strata::GeneratorVersion::RADIAL_SHELL;
            settings.materialien.get_mut(&MaterialId::Ice).unwrap().dicke_max_m = 6.0;
        } else if version == 3 {
            settings.generator_version = crate::balancing::strata::GeneratorVersion::FULL_RADIAL_SHELL;
            settings.materialien.get_mut(&MaterialId::Ice).unwrap().dicke_max_m = 34.0;
            settings.verteilung.max_saeule_m = 34.0;
            settings.relief.start_uebergang_m = 240.0;
        }
        let profile = settings.freeze(WorldSeed(77), &values.welt).unwrap();
        let grid = PlanetGrid::new(profile.radius_m, profile.hex_ziel_m2);
        let home = HomeBase::preview(&grid, &values.homebase);
        let mut host = VolumeRound::new(profile.clone(), &grid, &home).unwrap();
        let mut wallet = Ledger::default();
        assert_volume_scan(&host, &grid);
        let partial = travel(home.anchor, home.forward, if shell { grid.radius() * 1.7 } else { 24.0 }, grid.radius());
        let other_hex = grid.hex_at(travel(home.anchor, home.right(), 25.0, grid.radius()));
        let other = grid.center(other_hex);
        let radius = grid.corners(other_hex).iter()
            .map(|&d| other.angle_between(d) * grid.radius()).fold(0.0, f64::max) + 0.25;
        for work in [
            hit(partial, 0.07, ToolFamily::Flame, 317),
            hit(partial, 0.07, ToolFamily::Flame, 1),
            hit(other, radius, ToolFamily::Plasma, 500_000_000),
        ] {
            host.process(&grid, &values, &mut wallet, &[work]).unwrap();
            assert_volume_scan(&host, &grid);
        }
        assert!(host.removed_m3() > 0.0 && wallet.earned > 0.0);
        assert!(host.excavation.completed_count() > 0, "actual E101 closure required");
        assert!(!host.excavation.is_complete(grid.hex_at(partial)));
        assert_eq!(host.excavation.completed_count(), wallet.completed as usize);
        let saved = VolumeSave::from_excavation(&profile, &host.excavation, &host.accounting, host.simulation_tick).unwrap();
        let payload = encode_payload(&SaveSnapshot {
            balancing: values.clone(),
            states: vec![StateBlob { key: "runde".into(), data: postcard::to_stdvec(&RoundInfo { seed: profile.seed.0 }).unwrap() }],
            world: SavedWorld::Volume(saved.clone()),
        }).unwrap();
        let decoded = decode_payload(&payload).unwrap();
        let SavedWorld::Volume(snapshot) = decoded.world else { panic!("volume lost") };
        assert_eq!(snapshot, saved);
        let mut guest = VolumeRound::new(snapshot.profile.clone(), &grid, &home).unwrap();
        // Production V4 and guest snapshot both stage through this validated
        // detached generated excavation path; no cache is on those wires.
        guest.excavation = snapshot.stage_generated_excavation(&grid, &guest).unwrap();
        guest.accounting = snapshot.accounting.clone();
        guest.simulation_tick = snapshot.simulation_tick;
        assert_eq!(guest.removed_m3().to_bits(), host.removed_m3().to_bits());
        assert_eq!(guest.field_progress_mean(grid.len()).to_bits(), host.field_progress_mean(grid.len()).to_bits());
        assert_volume_scan(&guest, &grid);
        assert_eq!(VolumeSave::from_excavation(&profile, &guest.excavation, &guest.accounting, guest.simulation_tick).unwrap(), saved);
        // Next actual host edit after snapshot; only current absolute changed
        // fields/tiles sent to the same E97 delta install entry as real E103.
        host.net_dirty.clear();
        host.net_dirty_fields.clear();
        let before = host.removed_m3();
        let (_, receipt) = host.process(&grid, &values, &mut wallet,
            &[hit(partial, 0.12, ToolFamily::Plasma, 100_000)]).unwrap();
        assert!(receipt.is_some() && host.removed_m3() > before);
        let tiles = host.net_dirty.iter().map(|&key| (key, host.excavation.depth().snapshot_patch(key))).collect::<Vec<_>>();
        let fields = host.net_dirty_fields.iter().map(|&h| (h, host.excavation.field(h).unwrap().clone())).collect::<Vec<_>>();
        let baseline = guest.strata.baseline(&grid, &guest.relief);
        guest.excavation.install_replica_update(&grid, &baseline, &guest.rules, &tiles, &fields).unwrap();
        let matched = guest.excavation.statistics();
        assert_eq!(matched, host.excavation.statistics());
        // Repeated absolute update cannot add duplicate statistics. Currency
        // still belongs exclusively to E101, already booked on the host.
        guest.excavation.install_replica_update(&grid, &baseline, &guest.rules, &tiles, &fields).unwrap();
        assert_eq!(guest.excavation.statistics(), matched);
        assert_volume_scan(&guest, &grid);
        assert_volume_scan(&host, &grid);
    }
}
