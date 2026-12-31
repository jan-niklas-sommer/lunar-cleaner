//! E268 selected gas-to-electric cumulative evidence, separate from the
//! historical solar/withdrawal snapshot. Only the real paid supply owner may
//! commit actual transfer readback; no independent resource, wallet or tick.
use super::{BuildingId,MAX_BUILDINGS,MAX_TICK_S,bounded_rows,power_add,power_count,energy_close};
use super::gas_generator::{FrozenGasGeneratorTerms,GeneratorTransferRead};
use serde::{Deserialize,Deserializer,Serialize};
use std::collections::BTreeMap;

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub(crate) struct GeneratorLink{
    pub generator:BuildingId,pub gas_from:BuildingId,pub root:BuildingId,pub storage:BuildingId,
}
impl GeneratorLink{
    fn ordered(self)->bool{
        self.root<=self.gas_from&&self.gas_from<self.generator&&self.storage<self.generator
            &&self.storage!=self.root&&self.storage!=self.gas_from
    }
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
struct TermsBits{purchase:u64,output:u64,gas:u64,ratio:u64,root_rate:u64,storage_cap:u64}
impl TermsBits{
    fn new(t:FrozenGasGeneratorTerms,root_rate:f64,storage_cap:f64)->Result<Self,String>{
        if !root_rate.is_finite()||root_rate<=0.||!storage_cap.is_finite()||storage_cap<=0.{
            return Err("invalid actual generator root/storage terms".into());
        }
        Ok(Self{purchase:t.purchase_euros().to_bits(),output:t.output_kw().to_bits(),gas:t.gas_l_per_s().to_bits(),
            ratio:t.litres_per_kwh().to_bits(),root_rate:root_rate.to_bits(),storage_cap:storage_cap.to_bits()})
    }
    fn root_rate(self)->f64{f64::from_bits(self.root_rate)}
    fn storage_cap(self)->f64{f64::from_bits(self.storage_cap)}
    fn gas_rate(self)->f64{f64::from_bits(self.gas)}
    fn output_rate(self)->f64{f64::from_bits(self.output)/3600.}
    fn ratio(self)->f64{f64::from_bits(self.ratio)}
}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
struct LastTransfer{dt:u64,bits:[u64;4]}
impl LastTransfer{
    fn new(dt_s:f64,read:GeneratorTransferRead)->Self{Self{dt:dt_s.to_bits(),bits:[read.root_before_l.to_bits(),
        read.root_after_l.to_bits(),read.storage_before_kwh.to_bits(),read.storage_after_kwh.to_bits()]}}
    fn dt(self)->f64{f64::from_bits(self.dt)}
    fn read(self)->GeneratorTransferRead{let [a,b,c,d]=self.bits.map(f64::from_bits);
        GeneratorTransferRead{root_before_l:a,root_after_l:b,storage_before_kwh:c,storage_after_kwh:d}}
    fn validate(self,t:FrozenGasGeneratorTerms,b:TermsBits)->Result<GeneratorTransferRead,String>{
        let dt=self.dt();let read=self.read();
        if !dt.is_finite()||dt<=0.||dt>MAX_TICK_S{return Err("invalid actual generator frame time".into());}
        // Recreate only this bounded representable transfer, not the world.
        // Exact comparison rejects nominal, excessive or rounded-up stock.
        let expected=t.plan(dt,read.root_before_l,b.root_rate()*dt,read.storage_before_kwh,b.storage_cap())?
            .ok_or("generator evidence has no positive real transfer")?
            .consume(read.root_before_l,read.storage_before_kwh)?;
        if Self::new(dt,expected)!=self{return Err("generator read differs from exact accepted transfer".into());}
        Ok(read)
    }
}
#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
struct GeneratorRow{gas_l:f64,installed_kwh:f64,count:u64,last_frame:u64,last:LastTransfer,before_gas_l:f64,before_installed_kwh:f64}
#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
struct RootRow{gas_l:f64,frames:u64,last_frame:u64,last_dt:u64,last_used_l:f64,last_before_l:f64}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
struct StorageRow{last_frame:u64,first_before:u64,last_after:u64,count:u32}
#[derive(Clone,Copy,Debug,Default)]
pub(crate) struct GeneratedStorageRead{pub installed_kwh:f64,pub count:u64}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub(crate) struct GeneratorPowerSnapshot{
    schema:u16,terms:TermsBits,
    #[serde(deserialize_with="links")]
    links:Vec<GeneratorLink>,
    #[serde(deserialize_with="generators")]
    generators:Vec<(BuildingId,GeneratorRow)>,
    #[serde(deserialize_with="roots")]
    roots:Vec<(BuildingId,RootRow)>,
    #[serde(deserialize_with="storages")]
    storages:Vec<(BuildingId,StorageRow)>,
    last_frame:u64,
}
fn links<'de,D:Deserializer<'de>>(d:D)->Result<Vec<GeneratorLink>,D::Error>{bounded_rows::<D,GeneratorLink,MAX_BUILDINGS>(d)}
fn generators<'de,D:Deserializer<'de>>(d:D)->Result<Vec<(BuildingId,GeneratorRow)>,D::Error>{bounded_rows::<D,(BuildingId,GeneratorRow),MAX_BUILDINGS>(d)}
fn roots<'de,D:Deserializer<'de>>(d:D)->Result<Vec<(BuildingId,RootRow)>,D::Error>{bounded_rows::<D,(BuildingId,RootRow),MAX_BUILDINGS>(d)}
fn storages<'de,D:Deserializer<'de>>(d:D)->Result<Vec<(BuildingId,StorageRow)>,D::Error>{bounded_rows::<D,(BuildingId,StorageRow),MAX_BUILDINGS>(d)}
fn positive(v:f64)->bool{v.is_finite()&&v>0.}
fn capped(v:f64,cap:f64,n:u64)->bool{v.is_finite()&&cap.is_finite()&&(v<=cap||energy_close(v,cap,n))}
fn count_add(a:u64,b:u64)->Result<u64,String>{a.checked_add(b).ok_or("generator evidence count overflow".into())}
fn valid_chronology(count:u64,last:u64,tick:u64)->bool{count>0&&count<=last&&last<=tick}
fn valid_before(count:u64,before:f64)->bool{if count==1{before.to_bits()==0.0f64.to_bits()}else{positive(before)}}
fn changed_positive(old:f64,new:f64,cap:f64,n:u64)->bool{new>old&&capped(new,old+cap,n)}
impl GeneratorPowerSnapshot{
    pub(crate) fn fresh(t:FrozenGasGeneratorTerms,root_rate:f64,storage_cap:f64)->Result<Self,String>{
        // The separate frozen recipe validation/identity bytes are checked by
        // the actual IndustrySettings on fresh/restore, never a path default.
        t.frozen_identity_bytes()?;
        Ok(Self{schema:1,terms:TermsBits::new(t,root_rate,storage_cap)?,links:Vec::new(),generators:Vec::new(),roots:Vec::new(),storages:Vec::new(),last_frame:0})
    }
    /// Append only after the actual canonical paid topology purchase.
    /// These are cross-checked against the real restored root resolution.
    pub(crate) fn append_link(&mut self,link:GeneratorLink)->Result<(),String>{
        if !link.ordered()||self.links.len()>=MAX_BUILDINGS||self.links.last().is_some_and(|p|p.generator>=link.generator){
            return Err("invalid/new generator paid topology order".into());
        }
        self.links.push(link);Ok(())
    }
    pub(crate) fn links(&self)->&[GeneratorLink]{&self.links}
    fn link(&self,id:BuildingId)->Option<GeneratorLink>{self.links.binary_search_by_key(&id,|l|l.generator).ok().map(|i|self.links[i])}
    fn generator(&self,id:BuildingId)->Option<GeneratorRow>{self.generators.binary_search_by_key(&id,|r|r.0).ok().map(|i|self.generators[i].1)}
    fn root(&self,id:BuildingId)->Option<RootRow>{self.roots.binary_search_by_key(&id,|r|r.0).ok().map(|i|self.roots[i].1)}
    fn storage(&self,id:BuildingId)->Option<StorageRow>{self.storages.binary_search_by_key(&id,|r|r.0).ok().map(|i|self.storages[i].1)}
    /// Initial selected generator-only gas use. Actual caller supplies the
    /// same root budget/stock as the sole GlobalSupply transaction and commits
    /// both after-values synchronously only when this complete record succeeds.
    /// Future other gas consumers require shared root evidence, not a bypass.
    pub(crate) fn record(&mut self,t:FrozenGasGeneratorTerms,frame:u64,dt_s:f64,link:GeneratorLink,
        read:GeneratorTransferRead)->Result<(),String>{
        if self.schema!=1||frame==0||frame<self.last_frame||self.link(link.generator)!=Some(link)||self.terms!=TermsBits::new(t,self.terms.root_rate(),self.terms.storage_cap())?{
            return Err("unmatched actual generator frame/terms/paid link".into());
        }
        let last=LastTransfer::new(dt_s,read);let read=last.validate(t,self.terms)?;
        let old=self.generator(link.generator);let root=self.root(link.root);
        if old.is_some_and(|r|r.last_frame>=frame)||root.is_some_and(|r|r.last_frame>frame){return Err("replayed/old generator transfer frame".into());}
        let same=root.is_some_and(|r|r.last_frame==frame);
        let prior=root.filter(|_|same).map_or(0.0,|r|r.last_used_l);
        if read.root_before_l.to_bits()!=prior.to_bits()||same&&root.is_some_and(|r|r.last_dt!=last.dt){
            return Err("generator root frame does not continue exact shared gas budget".into());
        }
        let before_gas_l=old.map_or(0.,|r|r.gas_l);let before_installed_kwh=old.map_or(0.,|r|r.installed_kwh);
        let row=GeneratorRow{gas_l:power_add(before_gas_l,read.consumed_l())?,
            installed_kwh:power_add(before_installed_kwh,read.installed_kwh())?,
            count:power_count(old.map_or(0,|r|r.count))?,last_frame:frame,last,before_gas_l,before_installed_kwh};
        let frames=if same{root.unwrap().frames}else{power_count(root.map_or(0,|r|r.frames))?};
        let last_before_l=root.map_or(0.,|r|if same{r.last_before_l}else{r.gas_l});
        let gas_l=power_add(last_before_l,read.root_after_l)?;
        if root.is_some_and(|r|gas_l<=r.gas_l){return Err("cumulative root gas no longer representable".into());}
        let new_root=RootRow{gas_l,frames,last_frame:frame,last_dt:last.dt,last_used_l:read.root_after_l,last_before_l};
        let prior_storage=self.storage(link.storage);
        let same_storage=prior_storage.is_some_and(|r|r.last_frame==frame);
        if same_storage&&prior_storage.is_some_and(|r|r.last_after!=last.bits[2]){
            return Err("generator storage frame overlaps or skips actual installed stock".into());
        }
        let new_storage=if same_storage{let old=prior_storage.unwrap();StorageRow{last_frame:frame,first_before:old.first_before,
            last_after:last.bits[3],count:old.count.checked_add(1).ok_or("generator storage frame count exhausted")?}}
            else{StorageRow{last_frame:frame,first_before:last.bits[2],last_after:last.bits[3],count:1}};
        let gi=self.generators.binary_search_by_key(&link.generator,|r|r.0);
        let ri=self.roots.binary_search_by_key(&link.root,|r|r.0);
        let si=self.storages.binary_search_by_key(&link.storage,|r|r.0);
        if gi.is_err()&&self.generators.len()>=MAX_BUILDINGS||ri.is_err()&&self.roots.len()>=MAX_BUILDINGS
            ||si.is_err()&&self.storages.len()>=MAX_BUILDINGS||new_storage.count as usize>MAX_BUILDINGS{
            return Err("generator evidence row cap".into());
        }
        // All validation/arithmetic precedes mutation, including both rows.
        match gi{Ok(i)=>self.generators[i].1=row,Err(i)=>self.generators.insert(i,(link.generator,row))}
        match ri{Ok(i)=>self.roots[i].1=new_root,Err(i)=>self.roots.insert(i,(link.root,new_root))}
        match si{Ok(i)=>self.storages[i].1=new_storage,Err(i)=>self.storages.insert(i,(link.storage,new_storage))}
        self.last_frame=frame;Ok(())
    }
    /// One fold over generators; floating-point order within each store is
    /// unchanged. Missing actual links and checked overflows still fail closed.
    pub(crate) fn generated_by_storage(&self)->Result<BTreeMap<BuildingId,GeneratedStorageRead>,String>{
        let mut totals=BTreeMap::<BuildingId,GeneratedStorageRead>::new();
        for (generator,row) in &self.generators{
            let store=self.link(*generator).ok_or("generator evidence without paid link")?.storage;
            let r=totals.entry(store).or_default();
            r.installed_kwh=power_add(r.installed_kwh,row.installed_kwh)?;
            r.count=count_add(r.count,row.count)?;
        }Ok(totals)
    }
    #[cfg(test)]
    fn generated_for_storage(&self,id:BuildingId)->Result<GeneratedStorageRead,String>{
        let mut result=GeneratedStorageRead::default();
        for (generator,row) in &self.generators{
            if self.link(*generator).ok_or("generator evidence without paid link")?.storage==id{
                result.installed_kwh=power_add(result.installed_kwh,row.installed_kwh)?;
                result.count=count_add(result.count,row.count)?;
            }
        }Ok(result)
    }
    /// Detached restore: require exact actual frozen settings, paid root/link
    /// topology and confirmed owner frontier. No allocation based on frame IDs.
    pub(crate) fn validate(&self,t:FrozenGasGeneratorTerms,root_rate:f64,storage_cap:f64,actual_links:&[GeneratorLink],tick:u64)->Result<(),String>{
        t.frozen_identity_bytes()?;
        if self.schema!=1||self.terms!=TermsBits::new(t,root_rate,storage_cap)?||self.links.as_slice()!=actual_links
            ||self.links.len()>MAX_BUILDINGS||self.links.iter().any(|r|!r.ordered())||self.links.windows(2).any(|p|p[0].generator>=p[1].generator)
            ||self.generators.len()>MAX_BUILDINGS||self.generators.windows(2).any(|p|p[0].0>=p[1].0)
            ||self.roots.len()>MAX_BUILDINGS||self.roots.windows(2).any(|p|p[0].0>=p[1].0)
            ||self.storages.len()>MAX_BUILDINGS||self.storages.windows(2).any(|p|p[0].0>=p[1].0)
            ||self.last_frame!=self.roots.iter().map(|(_,r)|r.last_frame).max().unwrap_or(0){
            return Err("invalid exact selected generator evidence/topology".into());
        }
        // (root gas sum, operations, longest generator count, latest frame).
        let mut aggregate=BTreeMap::<BuildingId,(f64,u64,u64,u64)>::new();
        let mut latest=BTreeMap::<BuildingId,Vec<GeneratorTransferRead>>::new();
        let mut root_deadlines=BTreeMap::<BuildingId,BTreeMap<u64,u64>>::new();
        let mut stock_groups=BTreeMap::<(BuildingId,u64),Vec<GeneratorTransferRead>>::new();
        for (id,r) in &self.generators{
            let link=self.link(*id).ok_or("generator transfer without paid topology")?;
            let root=self.root(link.root).ok_or("generator has no actual root evidence")?;
            let read=r.last.validate(t,self.terms)?;
            if !valid_chronology(r.count,r.last_frame,tick)||r.last_frame>root.last_frame||!positive(r.gas_l)||!positive(r.installed_kwh)
                ||!capped(read.consumed_l(),r.gas_l,r.count)||!capped(read.installed_kwh(),r.installed_kwh,r.count)
                ||!capped(r.gas_l,t.gas_l_per_s()*MAX_TICK_S*r.count as f64,r.count)
                ||!capped(r.installed_kwh,t.output_kw()*MAX_TICK_S/3600.*r.count as f64,r.count)
                ||!energy_close(r.gas_l,r.installed_kwh*t.litres_per_kwh(),r.count){
                return Err("invalid cumulative generator production".into());
            }
            // Exact last receipt closes its prior cumulative frontiers.
            if !valid_before(r.count,r.before_gas_l)||!valid_before(r.count,r.before_installed_kwh)
                ||power_add(r.before_gas_l,read.consumed_l())?.to_bits()!=r.gas_l.to_bits()
                ||power_add(r.before_installed_kwh,read.installed_kwh())?.to_bits()!=r.installed_kwh.to_bits()
                ||!capped(r.before_gas_l,t.gas_l_per_s()*MAX_TICK_S*(r.count-1) as f64,r.count)
                ||!capped(r.before_installed_kwh,t.output_kw()*MAX_TICK_S/3600.*(r.count-1) as f64,r.count)
                ||!energy_close(r.before_gas_l,r.before_installed_kwh*t.litres_per_kwh(),r.count){
                return Err("exact last generator receipt does not close cumulative quantities".into());
            }
            let deadline=root_deadlines.entry(link.root).or_default().entry(r.last_frame).or_default();*deadline=(*deadline).max(r.count);
            let storage=self.storage(link.storage).ok_or("missing generator storage frontier")?;
            if r.last_frame>storage.last_frame{return Err("generator receipt ahead of storage frontier".into());}
            stock_groups.entry((link.storage,r.last_frame)).or_default().push(read);
            let a=aggregate.entry(link.root).or_default();a.0=power_add(a.0,r.gas_l)?;a.1=count_add(a.1,r.count)?;
            a.2=a.2.max(r.count);a.3=a.3.max(r.last_frame);
            if r.last_frame==root.last_frame{
                if r.last.dt!=root.last_dt{return Err("inconsistent latest root dt".into());}
                latest.entry(link.root).or_default().push(read);
            }
        }
        for (id,r) in &self.roots{
            let &(sum,ops,max_count,last)=aggregate.get(id).ok_or("root evidence without actual generator use")?;
            let dt=f64::from_bits(r.last_dt);let cap=root_rate*dt;
            if !valid_chronology(r.frames,r.last_frame,tick)||r.last_frame!=last||r.frames<max_count||r.frames>ops
                ||!positive(dt)||dt>MAX_TICK_S||!positive(r.last_used_l)||r.last_used_l>cap||!positive(r.gas_l)
                ||!capped(r.last_used_l,r.gas_l,ops)||!capped(r.gas_l,root_rate*MAX_TICK_S*r.frames as f64,ops)
                ||!energy_close(r.gas_l,sum,ops){return Err("invalid shared cumulative generator root budget".into());}
            // Distinct recorded last frames must occupy distinct positive
            // root frames, even if different generators share earlier frames.
            let mut required=0u64;
            for (&deadline,&count) in root_deadlines.get(id).ok_or("missing root deadlines")?{
                required=power_count(required)?.max(count);
                if required>deadline{return Err("impossible shared root deadline chronology".into());}
            }
            if required>r.frames{return Err("shared root misses distinct positive frames".into());}
            let rows=latest.get_mut(id).ok_or("missing latest actual root transfers")?;
            rows.sort_by(|a,b|a.root_before_l.total_cmp(&b.root_before_l));
            let mut used=0.0f64;
            for read in rows{
                if read.root_before_l.to_bits()!=used.to_bits(){return Err("latest root transfer chain has a missing/overlapping receipt".into());}
                used=read.root_after_l;
            }
            if used.to_bits()!=r.last_used_l.to_bits()||!valid_before(r.frames,r.last_before_l)
                ||power_add(r.last_before_l,used)?.to_bits()!=r.gas_l.to_bits()
                ||!capped(r.last_before_l,root_rate*MAX_TICK_S*(r.frames-1) as f64,ops){
                return Err("latest root usage frontier changed".into());
            }
        }
        let mut complete=BTreeMap::new();
        for ((id,frame),rows) in &mut stock_groups{
            let frontier=self.storage(*id).ok_or("missing paid generator storage frontier")?;
            rows.sort_by(|a,b|a.storage_before_kwh.total_cmp(&b.storage_before_kwh));
            // Older groups may omit overwritten generator rows; still deny
            // any overlapping retained receipts. Latest group is complete.
            if rows.windows(2).any(|w|w[0].storage_after_kwh>w[1].storage_before_kwh
                ||*frame==frontier.last_frame&&w[0].storage_after_kwh.to_bits()!=w[1].storage_before_kwh.to_bits()){
                return Err("overlapping or incomplete generator storage receipt chain".into());
            }
            if *frame==frontier.last_frame{
                if rows.len()!=frontier.count as usize||rows.first().map(|r|r.storage_before_kwh.to_bits())!=Some(frontier.first_before)
                    ||rows.last().map(|r|r.storage_after_kwh.to_bits())!=Some(frontier.last_after){return Err("latest generator storage frontier changed".into());}
                complete.insert(*id,());
            }
        }
        if complete.len()!=self.storages.len(){return Err("generator storage frontier without actual latest receipts".into());}
        Ok(())
    }
    /// Both sides already validated against the actual detached paid topology,
    /// including separate real storage/source closure. Never rewrite a closed
    /// operation, prepend a link, or introduce old gas/energy/positive frames.
    pub(crate) fn validate_successor(&self,new:&Self,old_frame:u64)->Result<(),String>{
        if self.schema!=new.schema||self.terms!=new.terms||!new.links.starts_with(&self.links)
            ||self.last_frame>old_frame||new.last_frame<self.last_frame||new.last_frame!=self.last_frame&&new.last_frame<=old_frame{return Err("generator identity/paid topology changed".into());}
        for (id,old) in &self.generators{
            let next=new.generator(*id).ok_or("generator receipt evidence removed")?;
            generator_suffix(Some(*old),next,old_frame,self.terms)?;
        }
        for (id,next) in &new.generators{
            if self.generator(*id).is_none(){generator_suffix(None,*next,old_frame,self.terms)?;}
        }
        for (id,old) in &self.roots{
            let next=new.root(*id).ok_or("shared gas root evidence removed")?;
            root_suffix(Some(*old),next,old_frame,self.terms)?;
        }
        for (id,next) in &new.roots{
            if self.root(*id).is_none(){root_suffix(None,*next,old_frame,self.terms)?;}
        }
        for (id,old) in &self.storages{
            let next=new.storage(*id).ok_or("generator storage frontier removed")?;
            if next.last_frame<old.last_frame||next.last_frame==old.last_frame&&next!=*old
                ||next.last_frame!=old.last_frame&&next.last_frame<=old_frame{return Err("generator storage frontier rollback/rewrite".into());}
        }
        for (id,next) in &new.storages{
            if self.storage(*id).is_none()&&next.last_frame<=old_frame{return Err("retroactive generator storage frontier".into());}
        }Ok(())
    }
}
fn generator_suffix(old:Option<GeneratorRow>,next:GeneratorRow,old_frame:u64,t:TermsBits)->Result<(),String>{
    let (a,g,e) = old.map_or((0,0.,0.),|r|(r.count,r.gas_l,r.installed_kwh));
    if old.is_some_and(|r|r.last_frame>old_frame)||next.count<a{return Err("generator receipt rollback".into());}
    if next.count==a{
        let same=old.is_some_and(|r|r.gas_l.to_bits()==next.gas_l.to_bits()&&r.installed_kwh.to_bits()==next.installed_kwh.to_bits()
            &&r.last_frame==next.last_frame&&r.last==next.last&&r.before_gas_l.to_bits()==next.before_gas_l.to_bits()
            &&r.before_installed_kwh.to_bits()==next.before_installed_kwh.to_bits());
        if !same{return Err("rewritten prior generator receipt".into());}return Ok(());
    }
    let n=next.count-a;
    if next.last_frame<=old_frame||n>next.last_frame-old_frame
        ||!changed_positive(g,next.gas_l,t.gas_rate()*MAX_TICK_S*n as f64,next.count)
        ||!changed_positive(e,next.installed_kwh,t.output_rate()*MAX_TICK_S*n as f64,next.count)
        ||!energy_close(next.gas_l,g+(next.installed_kwh-e)*t.ratio(),next.count)
        ||(n==1&&(next.before_gas_l.to_bits()!=g.to_bits()||next.before_installed_kwh.to_bits()!=e.to_bits()))
        ||(n>1&&(!changed_positive(g,next.before_gas_l,t.gas_rate()*MAX_TICK_S*(n-1) as f64,next.count)
            ||!changed_positive(e,next.before_installed_kwh,t.output_rate()*MAX_TICK_S*(n-1) as f64,next.count))){
        return Err("new generator receipt exceeds actual open frames/terms".into());
    }Ok(())
}
fn root_suffix(old:Option<RootRow>,next:RootRow,old_frame:u64,t:TermsBits)->Result<(),String>{
    let (a,g)=old.map_or((0,0.),|r|(r.frames,r.gas_l));
    if old.is_some_and(|r|r.last_frame>old_frame)||next.frames<a{return Err("shared root frame rollback".into());}
    if next.frames==a{
        let same=old.is_some_and(|r|r.gas_l.to_bits()==next.gas_l.to_bits()&&r.last_frame==next.last_frame
            &&r.last_dt==next.last_dt&&r.last_used_l.to_bits()==next.last_used_l.to_bits()&&r.last_before_l.to_bits()==next.last_before_l.to_bits());
        if !same{return Err("rewritten prior root frame".into());}return Ok(());
    }
    let n=next.frames-a;
    // Cumulative root addition count can exceed distinct positive frames.
    let roundoff_count=next.frames.saturating_mul(MAX_BUILDINGS as u64);
    if next.last_frame<=old_frame||n>next.last_frame-old_frame
        ||!changed_positive(g,next.gas_l,t.root_rate()*MAX_TICK_S*n as f64,roundoff_count)
        ||(n==1&&next.last_before_l.to_bits()!=g.to_bits())
        ||(n>1&&!changed_positive(g,next.last_before_l,t.root_rate()*MAX_TICK_S*(n-1) as f64,roundoff_count)){
        return Err("new root gas use exceeds open frames".into());
    }Ok(())
}

#[cfg(test)]
mod source_regressions{
    use super::*;
    fn terms()->FrozenGasGeneratorTerms{FrozenGasGeneratorTerms::from_toml(include_str!("../../assets/forest-gas-generator.toml")).unwrap()}
    fn link(id:u32)->GeneratorLink{GeneratorLink{generator:BuildingId(id),gas_from:BuildingId(0),root:BuildingId(0),storage:BuildingId(1)}}
    #[test]
    fn actual_shared_gas_and_storage_evidence(){
        let t=terms();let mut s=GeneratorPowerSnapshot::fresh(t,2.,300.).unwrap();
        for i in 2..5{s.append_link(link(i)).unwrap();}
        let mut used=0.;let mut stored=0.;
        for i in 2..5{
            let r=t.plan(1.,used,2.,stored,300.).unwrap().unwrap().consume(used,stored).unwrap();
            s.record(t,1,1.,link(i),r).unwrap();assert!(s.record(t,1,1.,link(i),r).is_err());
            used=r.root_after_l;stored=r.storage_after_kwh;
        }
        s.validate(t,2.,300.,&s.links,1).unwrap();
        let generated=s.generated_for_storage(BuildingId(1)).unwrap();assert_eq!(generated.count,3);
        assert!(energy_close(generated.installed_kwh,stored,3));
        // Independent legacy oracle: same bitwise per-store sum/order, missing
        // stores default, malformed rows still fail instead of vanishing.
        let mut interleaved=s.clone();interleaved.links[1].storage=BuildingId(9);
        let all=interleaved.generated_by_storage().unwrap();
        for id in [BuildingId(1),BuildingId(9),BuildingId(22)]{
            let original=interleaved.generated_for_storage(id).unwrap();
            let grouped=all.get(&id).copied().unwrap_or_default();
            assert_eq!(grouped.count,original.count);
            assert_eq!(grouped.installed_kwh.to_bits(),original.installed_kwh.to_bits());
        }
        interleaved.links.pop();assert!(interleaved.generated_by_storage().is_err());
        let mut cross=GeneratorPowerSnapshot::fresh(t,2.,300.).unwrap();
        let a=link(3);let b=GeneratorLink{generator:BuildingId(4),gas_from:BuildingId(2),root:BuildingId(2),storage:BuildingId(1)};
        cross.append_link(a).unwrap();cross.append_link(b).unwrap();
        let first=t.plan(1.,0.,2.,0.,300.).unwrap().unwrap().consume(0.,0.).unwrap();
        cross.record(t,1,1.,a,first).unwrap();assert!(cross.record(t,1,1.,b,first).is_err());
        let second=t.plan(1.,0.,2.,first.storage_after_kwh,300.).unwrap().unwrap().consume(0.,first.storage_after_kwh).unwrap();
        cross.record(t,1,1.,b,second).unwrap();cross.validate(t,2.,300.,&cross.links,1).unwrap();
        let prior=s.clone();let r=t.plan(1.,0.,2.,stored,300.).unwrap().unwrap().consume(0.,stored).unwrap();
        s.record(t,2,1.,link(3),r).unwrap();s.validate(t,2.,300.,&s.links,2).unwrap();
        prior.validate_successor(&s,1).unwrap();assert!(prior.validate_successor(&s,2).is_err());
        let mut altered=prior.clone();altered.generators[0].1.installed_kwh*=2.;
        assert!(altered.validate(t,2.,300.,&altered.links,1).is_err());
        assert!(prior.validate_successor(&altered,1).is_err());
    }
}
