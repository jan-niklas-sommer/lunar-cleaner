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
        Ok(Self{profile,relief,biome,strata,excavation,rules,accounting:VolumeAccounting::default(),simulation_tick:0,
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
        self.excavation.field_ledgers().map(|(_,f)|f.removed_mm_cells.iter().sum::<u128>() as f64*f.reference_cell_area_m2/1000.0).sum::<f64>().max(0.0)
    }
    pub fn field_removed_m3(&self,hex:HexId)->f64{
        self.excavation.field(hex).map_or(0.0,|f|f.removed_mm_cells.iter().sum::<u128>() as f64*f.reference_cell_area_m2/1000.0)
    }
    /// Not a volumetric percentage: weighted whole-field completion measure.
    /// No global denominator at startup. UI explicitly labels this field progress.
    pub fn field_progress_mean(&self,field_count:usize)->f64{
        if field_count==0{return 0.0;}
        self.excavation.field_ledgers().map(|(_,f)|f.fraction_removed()).sum::<f64>()/field_count as f64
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
        self.simulation_tick=self.simulation_tick.checked_add(1).ok_or("Simulationstick übergelaufen")?;
        let baseline=self.strata.baseline(grid,&self.relief);
        let accounting=&mut self.accounting;
        let profile=&self.profile;
        let seq=accounting.last_seq().unwrap_or(0).checked_add(1).ok_or("Volumenbeleg übergelaufen")?;
        let mut receipt=None;
        // E97 rolls back changed COW patches and ledgers if the atomic wallet
        // rejects any cumulative volume/bonus information.
        let report=self.excavation.apply_checked(grid,&baseline,&self.rules,hits,|report|{
            receipt=accounting.book(ledger,seq,&report.deltas,values,profile)?;
            Ok(())
        })?;
        self.publish_dirty(report.deltas.iter().map(|d|d.hex));
        Ok((report,receipt))
    }
}
