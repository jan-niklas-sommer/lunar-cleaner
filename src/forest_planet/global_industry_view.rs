//! Bounded E268 Host-confirmed industry presentation, not an industry
//! authority, route owner, spend proof, transport authenticator or save.
//! Captures only actual settled rows from IndustryState and the same typed
//! order ledger. Guest-side decoding never reconstructs a mutable domain.
use super::{IndustryAuthority,IndustrySettings,IndustryState};
use crate::{
    global_automation::{JobId,RobotActivity,RobotId,RobotKind,MAX_ROBOTS,MAX_TICK_S},
    global_supply::{BuildKind,BuildingId,GasFieldId,MAX_BUILDINGS,MIN_PIPE_M,surface_distance},
    replica::WorldIdentity,
    save::ForestWorldIdentity,
    terrain::ForestTerrainSettings,
};
use bevy::math::DVec3;
use std::collections::BTreeSet;

const MAGIC:[u8;8]=*b"FRINDVW1";
const VERSION:u16=1;
// Explicit selected generator view. The fixed 52-byte building row is
// unchanged in size: only tag 4 uses the historically zero non-store word
// for the second original link ID (low u32, high u32 reserved zero).
const GENERATOR_MAGIC:[u8;8]=*b"FRINDVW2";
const GENERATOR_VERSION:u16=2;
const HEADER:usize=72;
const FIELD_BYTES:usize=28;
const BUILDING_BYTES:usize=52;
const ROBOT_BYTES:usize=52;
pub(crate) const MAX_INDUSTRY_VIEW_BYTES:usize=HEADER+MAX_BUILDINGS*(FIELD_BYTES+BUILDING_BYTES)+MAX_ROBOTS*ROBOT_BYTES+8;
// Exact shared wire cap; the raw transport does not pull industry state into
// historical path-only example consumers.
const _: [();MAX_INDUSTRY_VIEW_BYTES]=[();crate::transport::MAX_INDUSTRY_VIEW_BODY_BYTES];
const GROUND_TOLERANCE_M:f64=0.05; // bounded radial envelope only; native terrain proof is separate

fn hash(domain:&[u8],bytes:&[u8])->u64{
    domain.iter().chain(bytes).fold(0xcbf2_9ce4_8422_2325,|h,&v|(h^u64::from(v)).wrapping_mul(0x0000_0100_0000_01b3))
}
fn nonnegative(v:f64)->bool{v.is_finite()&&(v>0.||v.to_bits()==0)}
fn body_bits(v:DVec3)->[u64;3]{v.to_array().map(f64::to_bits)}
fn same_body(a:DVec3,b:DVec3)->bool{body_bits(a)==body_bits(b)}
fn same_optional(a:Option<f64>,b:Option<f64>)->bool{a.map(f64::to_bits)==b.map(f64::to_bits)}

/// Independent expected local/Host frozen terms, never parsed from the
/// presentation frame. The actual world profile remains the negotiation
/// authority; this secondary stamp prevents a mismatched local catalogue.
#[derive(Clone,Debug)]
pub(crate) struct IndustryViewTerms{
    world:WorldIdentity,stamp:u64,schema:u16,radius:f64,min_body:f64,max_body:f64,settings:IndustrySettings,
}
impl IndustryViewTerms{
    pub(crate) fn new(world:WorldIdentity,forest:&ForestWorldIdentity,settings:&IndustrySettings)->Result<Self,String>{
        Self::new_inner(world,forest,settings,false)
    }
    /// Explicit new shared generator profile only. The actual Host/Guest
    /// constructors must independently select matching frozen original
    /// terms and validate the native asset/scene; a packet cannot select it.
    pub(crate) fn new_generator_selected(world:WorldIdentity,forest:&ForestWorldIdentity,settings:&IndustrySettings)->Result<Self,String>{
        Self::new_inner(world,forest,settings,true)
    }
    fn new_inner(world:WorldIdentity,forest:&ForestWorldIdentity,settings:&IndustrySettings,generator_selected:bool)->Result<Self,String>{
        forest.validate()?;
        if generator_selected!=settings.generator_terms().is_some()||generator_selected&&!settings.robot_power_enabled(){
            return Err("industry view needs explicit matching generator/robot power terms".into());
        }
        if world.epoch==0||world.profile==0{return Err("invalid actual industry view world".into());}
        let s=&settings.supply;
        if [s.gasanschluss_preis,s.pipeline_preis_pro_m,s.speicher_preis,s.speicher_kwh,s.solarzelle_preis,s.kabel_max_m]
            .into_iter().any(|v|!v.is_finite()||v<=0.){
            return Err("invalid frozen industry view supply terms".into());
        }
        for kind in [RobotKind::Small,RobotKind::Large]{
            let p=settings.robots.profile(kind);
            if [p.preis,p.breite_m,p.tempo_m_pro_s].into_iter().any(|v|!v.is_finite()||v<=0.)
                ||!(p.breite_m*p.tempo_m_pro_s*MAX_TICK_S).is_finite(){
                return Err("invalid frozen industry view robot terms".into());
            }
        }
        let terrain=ForestTerrainSettings::from(forest.terrain);
        let(lo,hi)=terrain.elevation_bounds_m();
        let min_body=forest.radius_m+lo-GROUND_TOLERANCE_M;
        let max_body=forest.radius_m+hi+GROUND_TOLERANCE_M;
        if !min_body.is_finite()||!max_body.is_finite()||min_body<=0.||min_body>max_body{
            return Err("invalid frozen industry view radial envelope".into());
        }
        let mut bytes=postcard::to_stdvec(forest).map_err(|e|e.to_string())?;
        let frozen=settings.frozen_identity_bytes()?;
        bytes.extend((frozen.len()as u64).to_le_bytes());bytes.extend(frozen);
        let schema=if generator_selected{GENERATOR_VERSION}else{VERSION};
        let stamp=hash(if generator_selected{b"ForestIndustryView/frozen-v2"}else{b"ForestIndustryView/frozen-v1"},&bytes);
        Ok(Self{world,stamp,schema,radius:forest.radius_m,min_body,max_body,settings:settings.clone()})
    }
    pub(crate) fn generator_selected(&self)->bool{self.schema==GENERATOR_VERSION}
    pub(crate) fn world(&self)->WorldIdentity{self.world}
    fn ground(&self,p:DVec3)->bool{
        let r=p.length();p.is_finite()&&r.is_finite()&&(self.min_body..=self.max_body).contains(&r)
    }
}

/// Actual accepted paid rows (price is display-only, not a quote or debit).
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct IndustryFieldRead{pub id:GasFieldId,pub ground:DVec3}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct IndustryBuildingRead{
    pub id:BuildingId,pub kind:BuildKind,pub ground:DVec3,pub paid_euros:f64,pub stored_kwh:Option<f64>,
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct IndustryRobotRead{
    pub id:RobotId,pub kind:RobotKind,pub ground:DVec3,pub paid_euros:f64,pub job:Option<JobId>,
    pub activity:RobotActivity,pub last_confirmed_m2:f64,
}
/// The immutable physical subset of an already validated read. It contains
/// neither a mutable paid ledger nor a usable authorization to install
/// colliders. V14 remains optional; a mandatory structural lease must later
/// prove these exact rows on both peers, independently of this digest.
#[derive(Clone,Copy,Debug,PartialEq)]
pub(crate) struct IndustryBuildingPlacement{pub id:BuildingId,pub kind:BuildKind,pub ground:DVec3}
#[derive(Clone,Debug)]
pub(crate) struct IndustryStructuralRead{
    world:WorldIdentity,terms:u64,source:u64,frame:u64,revision:u64,
    fields:Vec<IndustryFieldRead>,buildings:Vec<IndustryBuildingPlacement>,
}
impl IndustryStructuralRead{
    pub(crate) fn world(&self)->WorldIdentity{self.world}
    pub(crate) fn source_sequence(&self)->u64{self.source}
    pub(crate) fn confirmed_frame(&self)->u64{self.frame}
    pub(crate) fn revision(&self)->u64{self.revision}
    pub(crate) fn fields(&self)->&[IndustryFieldRead]{&self.fields}
    pub(crate) fn buildings(&self)->&[IndustryBuildingPlacement]{&self.buildings}
    /// Exact rows, including floating-point bit patterns and all dependency
    /// IDs. Stock changes, source and confirmed frame are not topology.
    pub(crate) fn same_topology(&self,next:&Self)->bool{
        self.world==next.world&&self.terms==next.terms&&self.revision==next.revision
            &&self.fields.len()==next.fields.len()&&self.buildings.len()==next.buildings.len()
            &&self.fields.iter().zip(&next.fields).all(|(a,b)|a.id==b.id&&same_body(a.ground,b.ground))
            &&self.buildings.iter().zip(&next.buildings).all(|(a,b)|a.id==b.id&&a.kind==b.kind&&same_body(a.ground,b.ground))
    }
    /// Stable deterministic cache/diagnostic stamp only, never sole proof of
    /// equality, authority or receipt. Source/time/stock excluded deliberately.
    pub(crate) fn immutable_stamp(&self)->u64{
        let mut bytes=Vec::with_capacity(48+self.fields.len()*28+self.buildings.len()*36);
        for v in [self.world.epoch,self.world.profile,self.terms,self.revision]{bytes.extend(v.to_le_bytes());}
        bytes.extend((self.fields.len()as u32).to_le_bytes());bytes.extend((self.buildings.len()as u32).to_le_bytes());
        for f in &self.fields{bytes.extend(f.id.0.to_le_bytes());put_body(&mut bytes,f.ground);}
        for b in &self.buildings{
            let(tag,link)=match b.kind{BuildKind::Gasanschluss{field}=>(0,field.0),BuildKind::Pipeline{from}=>(1,from.0),
                BuildKind::Speicher=>(2,0),BuildKind::Solarzelle{speicher}=>(3,speicher.0),
                BuildKind::GasGenerator{..}=>return 0}; // structural_read rejects this unsupported legacy kind
            bytes.extend(b.id.0.to_le_bytes());bytes.extend([tag,0,0,0]);bytes.extend(link.to_le_bytes());put_body(&mut bytes,b.ground);
        }
        hash(b"ForestIndustryTopology/immutable-v1",&bytes)
    }
}
#[derive(Clone,Debug,PartialEq)]
pub(crate) struct IndustryView{
    world:WorldIdentity,terms:u64,schema:u16,source:u64,frame:u64,supply_revision:u64,job_frontier:u32,
    fields:Vec<IndustryFieldRead>,buildings:Vec<IndustryBuildingRead>,robots:Vec<IndustryRobotRead>,
}
impl IndustryView{
    pub(crate) fn generator_selected(&self)->bool{self.schema==GENERATOR_VERSION}
    pub(crate) fn world(&self)->WorldIdentity{self.world}
    pub(crate) fn source_sequence(&self)->u64{self.source}
    pub(crate) fn confirmed_frame(&self)->u64{self.frame}
    pub(crate) fn topology_revision(&self)->u64{self.supply_revision}
    pub(crate) fn fields(&self)->&[IndustryFieldRead]{&self.fields}
    pub(crate) fn buildings(&self)->&[IndustryBuildingRead]{&self.buildings}
    pub(crate) fn robots(&self)->&[IndustryRobotRead]{&self.robots}
    /// Static building/field geometry only. Robots stay explicitly
    /// unsupported until actual network motion, collision and work-authority
    /// proofs exist; never replace a present paid robot with empty space.
    pub(crate) fn structural_read(&self)->Result<IndustryStructuralRead,String>{
        // V15 remains its original static-only lane, including when a
        // generator-capable world is still empty. Only the distinct
        // selected combined native owner may interpret its complete rows.
        if self.generator_selected()||self.buildings.iter().any(|b|matches!(b.kind,BuildKind::GasGenerator{..})){
            return Err("generator profile needs explicit combined structural proof".into());}
        if !self.robots.is_empty(){return Err("network paid robot structural readiness is not implemented".into());}
        Ok(IndustryStructuralRead{world:self.world,terms:self.terms,source:self.source,frame:self.frame,
            revision:self.supply_revision,fields:self.fields.clone(),buildings:self.buildings.iter().map(|b|
                IndustryBuildingPlacement{id:b.id,kind:b.kind,ground:b.ground}).collect()})
    }

    /// Accept a raw V14 packet only with the actual current authenticated
    /// network binding, Frost sequence and independently confirmed V5 clock.
    /// The caller retains the last accepted typed view across rejoin only
    /// to reject rollback; it must invalidate the visible binding on every
    /// loss/recovery. No mutable industry or paid authority is returned.
    pub(crate) fn accept_transport(
        terms:&IndustryViewTerms,packet:&crate::transport::IndustryViewPacket,
        binding:crate::transport::SessionBinding,source:u64,clock:crate::global_world_time::WorldTimeSnapshot,
        previous:Option<&Self>,
    )->Result<Self,String>{
        clock.validate(binding.world.profile).map_err(str::to_string)?;
        if binding.world!=terms.world||packet.binding()!=binding||packet.source()!=source
            ||clock.confirmed_frame<packet.frame()
            ||clock.confirmed_frame-packet.frame()>crate::transport::INDUSTRY_VIEW_MAX_AGE_FRAMES{
            return Err("industry view lacks current authenticated Frost/WorldTime witness".into());
        }
        let next=Self::decode(terms,source,packet.frame(),packet.body())?;
        if let Some(old)=previous{old.validate_successor(&next,terms)?;}
        Ok(next)
    }
    /// Read-only panel data, carrying its actual as-of confirmed_frame.
    /// Never authorize collision/placement from this optional snapshot.
    pub(crate) fn readable_for(&self,observed:crate::transport::SessionBinding,
        current:Option<crate::transport::SessionBinding>,source:Option<u64>,
        clock:Option<crate::global_world_time::WorldTimeSnapshot>)->bool{
        current==Some(observed)&&observed.world==self.world&&source==Some(self.source)
            &&clock.is_some_and(|c|c.validate(self.world.profile).is_ok()&&c.confirmed_frame>=self.frame
                &&c.confirmed_frame-self.frame<=crate::transport::INDUSTRY_VIEW_MAX_AGE_FRAMES)
    }
    /// The actual bridge renews this opaque lifetime at reconnect or
    /// same-binding recovery, even when the Frost source is unchanged.
    pub(crate) fn readable_for_lease(&self,observed:crate::transport::SessionBinding,
        observed_lease:&std::sync::Arc<()>,current:crate::transport::SessionBinding,
        current_lease:&std::sync::Arc<()>,source:u64,clock:crate::global_world_time::WorldTimeSnapshot)->bool{
        std::sync::Arc::ptr_eq(observed_lease,current_lease)
            &&self.readable_for(observed,Some(current),Some(source),Some(clock))
    }
    fn validate(&self,t:&IndustryViewTerms)->Result<(),String>{
        if self.world!=t.world||self.terms!=t.stamp||self.schema!=t.schema||self.fields.len()>MAX_BUILDINGS
            ||self.buildings.len()>MAX_BUILDINGS||self.robots.len()>MAX_ROBOTS
            ||self.supply_revision!=(self.fields.len()+self.buildings.len())as u64
            ||self.frame==0&&(self.source!=0||self.supply_revision!=0||!self.robots.is_empty()||self.job_frontier!=0){
            return Err("foreign or oversized confirmed industry view".into());
        }
        if self.fields.windows(2).any(|p|p[0].id>=p[1].id)||self.fields.iter().any(|f|!t.ground(f.ground)){
            return Err("invalid actual industry field order/anchor".into());
        }
        let mut gas_fields=BTreeSet::new();
        for (i,b) in self.buildings.iter().enumerate(){
            if b.id.0 as usize!=i||!t.ground(b.ground)||!b.paid_euros.is_finite()||b.paid_euros<=0.{
                return Err("invalid actual paid industry building row".into());
            }
            // Links must point to already-existing actual topology; no
            // invented gas root or implicit flow/consumer.
            let prior=|id:BuildingId|self.buildings.get(id.0 as usize).filter(|p|p.id==id&&id.0<b.id.0);
            let terms=&t.settings.supply;
            let price=match b.kind{
                BuildKind::Gasanschluss{field}=>{
                    let at=self.fields.binary_search_by_key(&field,|f|f.id).map_err(|_|"missing confirmed field")?;
                    if !gas_fields.insert(field)||!same_body(self.fields[at].ground,b.ground){
                        return Err("foreign actual gas field connection".into());}
                    terms.gasanschluss_preis
                }
                BuildKind::Pipeline{from}=>{
                    let p=prior(from).filter(|p|matches!(p.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}))
                        .ok_or("missing actual prior gas link")?;
                    let length=surface_distance(p.ground,b.ground,t.radius).ok_or("invalid actual pipe distance")?;
                    if length<MIN_PIPE_M||length>std::f64::consts::PI*t.radius-MIN_PIPE_M{return Err("invalid actual pipe length".into());}
                    length*terms.pipeline_preis_pro_m
                }
                BuildKind::Speicher=>terms.speicher_preis,
                BuildKind::Solarzelle{speicher}=>{
                    let p=prior(speicher).filter(|p|p.kind==BuildKind::Speicher).ok_or("missing actual prior storage link")?;
                    if surface_distance(p.ground,b.ground,t.radius).is_none_or(|d|d>terms.kabel_max_m){
                        return Err("invalid actual solar cable span".into());}
                    terms.solarzelle_preis
                }
                BuildKind::GasGenerator{from,speicher}=>{
                    let generator=t.settings.generator_terms().filter(|_|t.generator_selected())
                        .ok_or("network generator read is not explicitly selected")?;
                    let gas=prior(from).filter(|p|matches!(p.kind,BuildKind::Gasanschluss{..}|BuildKind::Pipeline{..}))
                        .ok_or("missing actual prior generator gas link")?;
                    let store=prior(speicher).filter(|p|p.kind==BuildKind::Speicher)
                        .ok_or("missing actual prior generator storage link")?;
                    if from==speicher||surface_distance(store.ground,b.ground,t.radius).is_none_or(|d|d>terms.kabel_max_m){
                        return Err("invalid actual generator storage connection".into());}
                    let length=surface_distance(gas.ground,b.ground,t.radius).ok_or("invalid actual generator gas distance")?;
                    if length<MIN_PIPE_M||length>std::f64::consts::PI*t.radius-MIN_PIPE_M{return Err("invalid actual generator gas span".into());}
                    generator.quote(length,terms.pipeline_preis_pro_m)?
                },
            };
            if !price.is_finite()||price.to_bits()!=b.paid_euros.to_bits(){
                return Err("paid industry price differs from frozen actual terms".into());
            }
            match (b.kind,b.stored_kwh){
                (BuildKind::Speicher,Some(v)) if nonnegative(v)&&v<=terms.speicher_kwh=>{},
                (BuildKind::Speicher,_)=>return Err("missing or invalid actual storage stock".into()),
                (_,None)=>{},
                _=>return Err("non-storage building cannot contain kWh".into()),
            }
        }
        let mut jobs=BTreeSet::new();
        for (i,r) in self.robots.iter().enumerate(){
            let terms=t.settings.robots.profile(r.kind);
            let max=terms.breite_m*terms.tempo_m_pro_s*MAX_TICK_S;
            if r.id.0 as usize!=i||!t.ground(r.ground)||r.paid_euros.to_bits()!=terms.preis.to_bits()
                ||!nonnegative(r.last_confirmed_m2)||r.last_confirmed_m2>max+(max*1e-10).max(1e-10)
                ||r.job.is_some_and(|j|j.0>=self.job_frontier||!jobs.insert(j))
                ||r.job.is_none()!=matches!(r.activity,RobotActivity::Idle|RobotActivity::Complete)
                ||(r.last_confirmed_m2>0.)!=(r.activity==RobotActivity::Working){
                return Err("invalid actual paid robot pose/activity/receipt row".into());
            }
        }
        Ok(())
    }
    /// Monotone confirmed source/world/whole-frame presentation. Actual
    /// purchased structures/robot identities must never disappear or move
    /// (except robot body movement) and active job IDs cannot be replaced by
    /// a pre-existing retired ID. No inferred motion/work or price changes.
    pub(crate) fn validate_successor(&self,next:&Self,t:&IndustryViewTerms)->Result<(),String>{
        self.validate(t)?;next.validate(t)?;
        if next.source<self.source||next.frame<self.frame||next.supply_revision<self.supply_revision
            ||next.job_frontier<self.job_frontier||next.buildings.len()<self.buildings.len()||next.robots.len()<self.robots.len()
            ||self.fields.iter().any(|f|next.fields.binary_search_by_key(&f.id,|p|p.id).ok()
                .is_none_or(|i|!same_body(f.ground,next.fields[i].ground))){
            return Err("industry view rollback or removed confirmed row".into());
        }
        for(a,b)in self.buildings.iter().zip(&next.buildings){
            if a.id!=b.id||a.kind!=b.kind||!same_body(a.ground,b.ground)||a.paid_euros.to_bits()!=b.paid_euros.to_bits(){
                return Err("industry view changed immutable paid building".into());}
        }
        for(a,b)in self.robots.iter().zip(&next.robots){
            if a.id!=b.id||a.kind!=b.kind||a.paid_euros.to_bits()!=b.paid_euros.to_bits()
                ||b.job!=a.job&&b.job.is_some_and(|j|j.0<self.job_frontier){
                return Err("industry view changed paid robot identity or reused retired job".into());}
        }
        if next.robots.iter().skip(self.robots.len()).any(|r|r.job.is_some_and(|j|j.0<self.job_frontier)){
            return Err("new robot reused retired job".into());}
        if next.frame==self.frame{
            let exactly_same=next.source==self.source&&next.fields.len()==self.fields.len()
                &&next.buildings.len()==self.buildings.len()&&next.robots.len()==self.robots.len()
                &&next.supply_revision==self.supply_revision&&next.job_frontier==self.job_frontier
                &&self.buildings.iter().zip(&next.buildings).all(|(a,b)|same_optional(a.stored_kwh,b.stored_kwh))
                &&self.robots.iter().zip(&next.robots).all(|(a,b)|same_body(a.ground,b.ground)&&a.job==b.job
                    &&a.activity==b.activity&&a.last_confirmed_m2.to_bits()==b.last_confirmed_m2.to_bits());
            if !exactly_same{return Err("conflicting same-frame confirmed industry view".into());}
        }
        Ok(())
    }
    /// Fixed bounded payload, only from actual immutable read. Session auth
    /// and exact current Guest frost/world-time frontier belong to the outer
    /// transport; this body has no command/receipt/debit authority.
    pub(crate) fn encode(&self,t:&IndustryViewTerms)->Result<Vec<u8>,String>{
        self.validate(t)?;
        let n=exact_len(self.fields.len(),self.buildings.len(),self.robots.len())?;
        let mut out=Vec::with_capacity(n);
        out.extend(if self.generator_selected(){GENERATOR_MAGIC}else{MAGIC});out.extend(self.schema.to_le_bytes());out.extend(0u16.to_le_bytes());
        for v in [self.world.epoch,self.world.profile,self.terms,self.source,self.frame,self.supply_revision]{out.extend(v.to_le_bytes());}
        out.extend(self.job_frontier.to_le_bytes());
        for v in [self.fields.len(),self.buildings.len(),self.robots.len()]{out.extend((v as u16).to_le_bytes());}
        out.extend(0u16.to_le_bytes());
        for f in &self.fields{out.extend(f.id.0.to_le_bytes());put_body(&mut out,f.ground);}
        for b in &self.buildings{
            let(tag,link,word)=match b.kind{
                BuildKind::Gasanschluss{field}=>(0,field.0,0),
                BuildKind::Pipeline{from}=>(1,from.0,0),
                BuildKind::Speicher=>(2,0,b.stored_kwh.ok_or("actual storage stock missing")?.to_bits()),
                BuildKind::Solarzelle{speicher}=>(3,speicher.0,0),
                BuildKind::GasGenerator{from,speicher} if self.generator_selected()=>(4,from.0,u64::from(speicher.0)),
                _=>return Err("network generator encoding not selected".into())};
            out.extend(b.id.0.to_le_bytes());out.extend([tag,0,0,0]);out.extend(link.to_le_bytes());put_body(&mut out,b.ground);
            out.extend(b.paid_euros.to_bits().to_le_bytes());out.extend(word.to_le_bytes());
        }
        for r in &self.robots{
            out.extend(r.id.0.to_le_bytes());out.extend([robot_tag(r.kind),activity_tag(r.activity),u8::from(r.job.is_some()),0]);
            out.extend(r.job.map_or(0,|j|j.0).to_le_bytes());put_body(&mut out,r.ground);
            out.extend(r.paid_euros.to_bits().to_le_bytes());out.extend(r.last_confirmed_m2.to_bits().to_le_bytes());
        }
        let checksum=hash(if self.generator_selected(){b"ForestIndustryView/frame-v2"}else{b"ForestIndustryView/frame-v1"},&out);
        out.extend(checksum.to_le_bytes());
        if out.len()!=n{return Err("industry view encoded length mismatch".into());}
        Ok(out)
    }
    /// Decode only against actual independent frozen selected terms and
    /// exact current authenticated outer frost source + world-time frame.
    /// Preflight fixed counts/lengths/checksum BEFORE any row allocation.
    pub(crate) fn decode(t:&IndustryViewTerms,source:u64,frame:u64,bytes:&[u8])->Result<Self,String>{
        if bytes.len()<HEADER+8||bytes.len()>MAX_INDUSTRY_VIEW_BYTES{return Err("industry view frame bounds".into());}
        let mut h=Reader::new(&bytes[..HEADER]);
        if h.take::<8>()?!=(if t.generator_selected(){GENERATOR_MAGIC}else{MAGIC})||h.u16()?!=t.schema||h.u16()?!=0{
            return Err("industry view magic/version differs from selected terms".into());
        }
        let world=WorldIdentity{epoch:h.u64()?,profile:h.u64()?};
        let stamp=h.u64()?;let actual_source=h.u64()?;let actual_frame=h.u64()?;
        let supply_revision=h.u64()?;let job_frontier=h.u32()?;
        let nf=usize::from(h.u16()?);let nb=usize::from(h.u16()?);let nr=usize::from(h.u16()?);
        if h.u16()?!=0||!h.finished()||world!=t.world||stamp!=t.stamp||actual_source!=source||actual_frame!=frame
            ||exact_len(nf,nb,nr)?!=bytes.len(){
            return Err("foreign industry view world/profile/source/frame or length".into());
        }
        let end=bytes.len()-8;
        let mut tail=Reader::new(&bytes[end..]);
        if tail.u64()?!=hash(if t.generator_selected(){b"ForestIndustryView/frame-v2"}else{b"ForestIndustryView/frame-v1"},&bytes[..end]){
            return Err("industry view checksum".into());
        }
        let mut rows=Reader::new(&bytes[HEADER..end]);
        let mut fields=Vec::with_capacity(nf);let mut buildings=Vec::with_capacity(nb);let mut robots=Vec::with_capacity(nr);
        for _ in 0..nf{fields.push(IndustryFieldRead{id:GasFieldId(rows.u32()?),ground:rows.body()?});}
        for _ in 0..nb{
            let id=BuildingId(rows.u32()?);let[tag,a,b,c]=rows.take::<4>()?;let link=rows.u32()?;
            if [a,b,c]!=[0;3]{return Err("industry building reserved flags".into());}
            let ground=rows.body()?;let paid_euros=rows.f64()?;let word=rows.u64()?;
            let kind=match(tag,link){(0,id)=>BuildKind::Gasanschluss{field:GasFieldId(id)},
                (1,id)=>BuildKind::Pipeline{from:BuildingId(id)},(2,0)=>BuildKind::Speicher,
                (3,id)=>BuildKind::Solarzelle{speicher:BuildingId(id)},
                (4,id) if t.generator_selected()&&word<=u64::from(u32::MAX)=>
                    BuildKind::GasGenerator{from:BuildingId(id),speicher:BuildingId(word as u32)},
                _=>return Err("invalid industry building kind/link or generator second ID".into())};
            let stored_kwh=match kind{
                BuildKind::Speicher=>Some(f64::from_bits(word)),
                BuildKind::GasGenerator{..}=>None,
                _ if word==0=>None,
                _=>return Err("noncanonical non-storage stock".into()),
            };
            buildings.push(IndustryBuildingRead{id,kind,ground,paid_euros,stored_kwh});
        }
        for _ in 0..nr{
            let id=RobotId(rows.u32()?);let[k,a,has_job,reserved]=rows.take::<4>()?;let raw_job=rows.u32()?;
            if reserved!=0{return Err("industry robot reserved flag".into());}
            let kind=match k{0=>RobotKind::Small,1=>RobotKind::Large,_=>return Err("industry robot kind".into())};
            let activity=decode_activity(a).ok_or("industry robot activity")?;
            let job=match(has_job,raw_job){(0,0)=>None,(1,j)=>Some(JobId(j)),_=>return Err("industry robot job encoding".into())};
            let ground=rows.body()?;let paid_euros=rows.f64()?;let last_confirmed_m2=rows.f64()?;
            robots.push(IndustryRobotRead{id,kind,ground,paid_euros,job,activity,last_confirmed_m2});
        }
        if !rows.finished(){return Err("industry view trailing bytes".into());}
        let view=Self{world,terms:stamp,schema:t.schema,source,frame,supply_revision,job_frontier,fields,buildings,robots};
        view.validate(t)?;Ok(view)
    }
}
fn exact_len(fields:usize,buildings:usize,robots:usize)->Result<usize,String>{
    if fields>MAX_BUILDINGS||buildings>MAX_BUILDINGS||robots>MAX_ROBOTS{return Err("industry view row bounds".into());}
    Ok(HEADER+fields*FIELD_BYTES+buildings*BUILDING_BYTES+robots*ROBOT_BYTES+8)
}
fn put_body(out:&mut Vec<u8>,p:DVec3){for v in p.to_array(){out.extend(v.to_bits().to_le_bytes());}}
fn robot_tag(k:RobotKind)->u8{match k{RobotKind::Small=>0,RobotKind::Large=>1}}
fn activity_tag(a:RobotActivity)->u8{match a{
    RobotActivity::Idle=>0,RobotActivity::Paused=>1,RobotActivity::WaitingSupply=>2,RobotActivity::Blocked=>3,
    RobotActivity::Travelling=>4,RobotActivity::Working=>5,RobotActivity::Complete=>6,
}}
fn decode_activity(t:u8)->Option<RobotActivity>{Some(match t{
    0=>RobotActivity::Idle,1=>RobotActivity::Paused,2=>RobotActivity::WaitingSupply,3=>RobotActivity::Blocked,
    4=>RobotActivity::Travelling,5=>RobotActivity::Working,6=>RobotActivity::Complete,_=>return None,
})}
struct Reader<'a>{bytes:&'a[u8],at:usize}
impl<'a> Reader<'a>{
    fn new(bytes:&'a[u8])->Self{Self{bytes,at:0}}
    fn take<const N:usize>(&mut self)->Result<[u8;N],String>{
        let end=self.at.checked_add(N).ok_or("industry view cursor overflow")?;
        let value=self.bytes.get(self.at..end).ok_or("truncated industry view")?.try_into().map_err(|_|"industry view row width")?;
        self.at=end;Ok(value)
    }
    fn u16(&mut self)->Result<u16,String>{Ok(u16::from_le_bytes(self.take()?))}
    fn u32(&mut self)->Result<u32,String>{Ok(u32::from_le_bytes(self.take()?))}
    fn u64(&mut self)->Result<u64,String>{Ok(u64::from_le_bytes(self.take()?))}
    fn f64(&mut self)->Result<f64,String>{Ok(f64::from_bits(self.u64()?))}
    fn body(&mut self)->Result<DVec3,String>{Ok(DVec3::new(self.f64()?,self.f64()?,self.f64()?))}
    fn finished(&self)->bool{self.at==self.bytes.len()}
}
impl IndustryState{
    /// Real current accepted paid rows. Validate the existing total ledger
    /// against every exact purchase before reading, and require settled
    /// domain ticks. No copying retained job-route arrays or save snapshots.
    pub(crate) fn capture_confirmed_read(&self,owner:&impl IndustryAuthority,frame:u64)
        ->Result<(IndustryViewTerms,IndustryView),String>{
        self.capture_confirmed_read_inner(owner,frame,false)
    }
    /// Only the future matching actual combined Host owner selects this
    /// read. The legacy optional/V15 owner still uses the original method.
    pub(crate) fn capture_generator_confirmed_read(&self,owner:&impl IndustryAuthority,frame:u64)
        ->Result<(IndustryViewTerms,IndustryView),String>{
        self.capture_confirmed_read_inner(owner,frame,true)
    }
    fn capture_confirmed_read_inner(&self,owner:&impl IndustryAuthority,frame:u64,generator_selected:bool)
        ->Result<(IndustryViewTerms,IndustryView),String>{
        self.check_owner(owner)?;
        if generator_selected&&!self.supply.generator_enabled(){return Err("actual selected generator source unavailable".into());}
        if !self.supply.confirmed_read_settled()||!self.robots.confirmed_read_settled()
            ||self.last_tick!=self.supply.last_tick()||self.last_tick!=self.robots.last_tick()
            ||self.last_tick!=((frame!=0).then_some(frame)){
            return Err("industry view needs settled actual current domain tick".into());
        }
        self.validate_orders(owner)?;
        let terms=if generator_selected{IndustryViewTerms::new_generator_selected(self.world,&self.forest,&self.settings)?}
            else{IndustryViewTerms::new(self.world,&self.forest,&self.settings)?};
        let view=IndustryView{world:self.world,terms:terms.stamp,schema:terms.schema,source:owner.confirmed_frontier(),frame,
            supply_revision:self.supply.confirmed_topology_revision(),job_frontier:self.robots.confirmed_job_frontier(),
            fields:self.supply.revealed_fields().iter().map(|(&id,&ground)|IndustryFieldRead{id,ground}).collect(),
            buildings:self.supply.paid_rows().map(|(b,p)|IndustryBuildingRead{id:b.id,kind:b.kind,ground:b.ground,
                paid_euros:p.euros,stored_kwh:self.supply.stored_kwh(b.id)}).collect(),
            robots:self.robots.paid_rows().map(|(r,p)|IndustryRobotRead{id:r.id,kind:r.kind,ground:r.ground,paid_euros:p.euros,
                job:r.job(),activity:r.activity,last_confirmed_m2:r.last_confirmed_m2}).collect(),
        };
        view.validate(&terms)?;Ok((terms,view))
    }
}
#[cfg(test)]
mod tests{
    use super::*;
    use crate::{layout::{ForestLayout,ForestLayoutSettings},terrain::ForestTerrain,global_save_adapter::global_save_profile};
    #[test]
    fn bounded_fixed_industry_view_exact_frame_and_paid_topology(){
        let terrain=ForestTerrain::new(42,2000.).unwrap();
        let layout=ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap();
        let profile=global_save_profile(&terrain,&layout,0.15).unwrap();
        let settings=IndustrySettings::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        let world=WorldIdentity{epoch:3,profile:7};
        let t=IndustryViewTerms::new(world,profile.identity(),&settings).unwrap();
        // Codec fixture only: actual capture separately validates the sole
        // live paid ledger. This fixture never mints an owner or spend.
        let ground=terrain.ground_position(DVec3::X).unwrap();
        let robot_ground=terrain.ground_position(DVec3::Z).unwrap();
        let view=IndustryView{world,terms:t.stamp,schema:t.schema,source:9,frame:13,supply_revision:1,job_frontier:0,fields:vec![],
            buildings:vec![IndustryBuildingRead{id:BuildingId(0),kind:BuildKind::Speicher,ground,
                paid_euros:settings.supply.speicher_preis,stored_kwh:Some(0.)}],
            robots:vec![IndustryRobotRead{id:RobotId(0),kind:RobotKind::Small,ground:robot_ground,
                paid_euros:settings.robots.profile(RobotKind::Small).preis,job:None,activity:RobotActivity::Idle,last_confirmed_m2:0.}],
        };
        assert!(view.structural_read().is_err());
        let mut static_view=view.clone();static_view.robots.clear();
        let static_topology=static_view.structural_read().unwrap();
        let mut newer=static_view.clone();newer.frame+=1;newer.source+=1;
        newer.buildings[0].stored_kwh=Some(settings.supply.speicher_kwh);
        let same=newer.structural_read().unwrap();
        assert!(static_topology.same_topology(&same));
        assert_eq!(static_topology.immutable_stamp(),same.immutable_stamp());
        newer.buildings[0].ground=robot_ground;
        let moved=newer.structural_read().unwrap();
        assert!(!static_topology.same_topology(&moved));
        assert_ne!(static_topology.immutable_stamp(),moved.immutable_stamp());
        let bytes=view.encode(&t).unwrap();
        let decoded=IndustryView::decode(&t,9,13,&bytes).unwrap();assert_eq!(view,decoded);
        let binding=crate::transport::SessionBinding::new(world,2,1).unwrap();
        let other=crate::transport::SessionBinding::new(world,2,2).unwrap();
        let wire=crate::transport::encode_industry_view_payload(binding,bytes.clone()).unwrap();
        let packet=crate::transport::decode_industry_view_payload(binding,&wire).unwrap();
        let clock=crate::global_world_time::WorldTimeSnapshot{version:1,authority_profile:world.profile,
            confirmed_frame:13,phase_tick:13,carry_bits:0};
        assert_eq!(IndustryView::accept_transport(&t,&packet,binding,9,clock,None).unwrap(),view);
        assert!(IndustryView::accept_transport(&t,&packet,other,9,clock,None).is_err());
        assert!(IndustryView::accept_transport(&t,&packet,binding,8,clock,None).is_err());
        let future=crate::global_world_time::WorldTimeSnapshot{confirmed_frame:12,phase_tick:12,..clock};
        assert!(IndustryView::accept_transport(&t,&packet,binding,9,future,None).is_err());
        let expired=crate::global_world_time::WorldTimeSnapshot{confirmed_frame:44,phase_tick:44,..clock};
        assert!(IndustryView::accept_transport(&t,&packet,binding,9,expired,None).is_err());
        assert!(view.readable_for(binding,Some(binding),Some(9),Some(clock)));
        assert!(!view.readable_for(binding,Some(other),Some(9),Some(clock)));
        assert!(!view.readable_for(binding,None,Some(9),Some(clock)));
        assert!(!view.readable_for(binding,Some(binding),Some(10),Some(clock)));
        assert!(!view.readable_for(binding,Some(binding),Some(9),Some(expired)));
        let lease=std::sync::Arc::new(());
        let same_binding_after_recovery=std::sync::Arc::new(());
        assert!(view.readable_for_lease(binding,&lease,binding,&lease,9,clock));
        assert!(!view.readable_for_lease(binding,&lease,binding,&same_binding_after_recovery,9,clock));


        assert!(IndustryView::decode(&t,9,14,&bytes).is_err());
        assert!(IndustryView::decode(&t,8,13,&bytes).is_err());
        let mut bad=bytes.clone();bad[64..66].copy_from_slice(&u16::MAX.to_le_bytes());
        assert!(IndustryView::decode(&t,9,13,&bad).is_err());
        let mut next=decoded.clone();next.frame+=1;next.buildings[0].stored_kwh=Some(settings.supply.speicher_kwh);
        decoded.validate_successor(&next,&t).unwrap();
        let mut conflict=next.clone();conflict.robots[0].ground=ground;
        assert!(next.validate_successor(&conflict,&t).is_err());
        assert!(next.validate_successor(&decoded,&t).is_err());
        let mut removed=next.clone();removed.frame+=1;removed.robots.clear();
        assert!(next.validate_successor(&removed,&t).is_err());
    }
}


#[cfg(test)]
mod selected_generator_view_source_tests{
    use super::*;
    use crate::{global_automation::RobotPowerTerms,global_supply::gas_generator::FrozenGasGeneratorTerms,
        global_save_adapter::global_save_profile,layout::{ForestLayout,ForestLayoutSettings},terrain::ForestTerrain};
    #[test]
    fn generator_v2_preserves_both_prior_links_price_and_old_lane_rejection(){
        let terrain=ForestTerrain::new(42,2000.).unwrap();
        let layout=ForestLayout::new(&terrain,ForestLayoutSettings::default()).unwrap();
        let profile=global_save_profile(&terrain,&layout,0.15).unwrap();
        let legacy=IndustrySettings::from_toml(include_str!("../../assets/balancing.toml")).unwrap();
        let generator=FrozenGasGeneratorTerms::from_toml(include_str!("../../assets/forest-gas-generator.toml")).unwrap();
        let power=RobotPowerTerms::from_toml("[waldroboter_strom]\nkleiner_roboter_kw=4.0\ngrosser_roboter_kw=18.0").unwrap();
        let settings=legacy.clone().with_robot_power_terms(power).unwrap().with_generator_terms(generator).unwrap();
        let world=WorldIdentity{epoch:3,profile:7};
        assert!(IndustryViewTerms::new(world,profile.identity(),&settings).is_err());
        assert!(IndustryViewTerms::new_generator_selected(world,profile.identity(),&legacy).is_err());
        let old=IndustryViewTerms::new(world,profile.identity(),&legacy).unwrap();
        let t=IndustryViewTerms::new_generator_selected(world,profile.identity(),&settings).unwrap();
        let ground=|metres:f64|{let a=metres/2000.;terrain.sample(DVec3::new(a.sin(),a.cos(),0.)).unwrap().ground_position()};
        let gas=ground(0.);let store=ground(20.);let generator_ground=ground(10.);
        let quote=generator.quote(surface_distance(gas,generator_ground,2000.).unwrap(),settings.supply.pipeline_preis_pro_m).unwrap();
        let view=IndustryView{world,terms:t.stamp,schema:t.schema,source:9,frame:13,supply_revision:4,job_frontier:0,
            fields:vec![IndustryFieldRead{id:GasFieldId(0),ground:gas}],
            buildings:vec![
                IndustryBuildingRead{id:BuildingId(0),kind:BuildKind::Gasanschluss{field:GasFieldId(0)},ground:gas,
                    paid_euros:settings.supply.gasanschluss_preis,stored_kwh:None},
                IndustryBuildingRead{id:BuildingId(1),kind:BuildKind::Speicher,ground:store,
                    paid_euros:settings.supply.speicher_preis,stored_kwh:Some(0.5)},
                IndustryBuildingRead{id:BuildingId(2),kind:BuildKind::GasGenerator{from:BuildingId(0),speicher:BuildingId(1)},
                    ground:generator_ground,paid_euros:quote,stored_kwh:None},
            ],robots:vec![]};
        let raw=view.encode(&t).unwrap();
        assert_eq!(&raw[..8],b"FRINDVW2");
        assert_eq!(raw.len(),HEADER+FIELD_BYTES+3*BUILDING_BYTES+8);
        let decoded=IndustryView::decode(&t,9,13,&raw).unwrap();
        assert_eq!(decoded,view);
        assert!(decoded.generator_selected()&&decoded.structural_read().is_err());
        assert!(IndustryView::decode(&old,9,13,&raw).is_err());
        let mut bad=decoded.clone();
        bad.buildings[2].kind=BuildKind::GasGenerator{from:BuildingId(0),speicher:BuildingId(0)};
        assert!(bad.encode(&t).is_err());
        let mut bad=decoded.clone();bad.buildings[2].paid_euros+=1.;
        assert!(bad.encode(&t).is_err());
        let mut bad=raw.clone();
        let second_link=HEADER+FIELD_BYTES+2*BUILDING_BYTES+44;
        bad[second_link+4]=1; // high u32 reserved, cannot smuggle a third link
        let end=bad.len()-8;
        let checksum=hash(b"ForestIndustryView/frame-v2",&bad[..end]);
        bad[end..].copy_from_slice(&checksum.to_le_bytes());
        assert!(IndustryView::decode(&t,9,13,&bad).is_err());
        let binding=crate::transport::SessionBinding::new(world,2,1).unwrap();
        let wire=crate::transport::encode_industry_view_payload(binding,raw.clone()).unwrap();
        let packet=crate::transport::decode_industry_view_payload(binding,&wire).unwrap();
        assert!(packet.generator_selected());
        assert!(crate::transport::industry_topology_body_frontier(binding,&raw).is_err());
        let c=crate::transport::HdCombinedTopologyChallenge{serial:1,source:9,frame:13,industry_revision:4,static_stamp:97};
        let station=crate::transport::CombinedStationRead{terms_stamp:13,fleet_model_tag:17,
            stage:crate::transport::CombinedStationStage::Base,paid:None};
        let frame=crate::transport::encode_hd_combined_topology_offer(binding,c,station,raw.clone()).unwrap();
        let offer=match crate::transport::decode_hd_combined_topology_host_message(binding,&frame).unwrap(){
            crate::transport::HdCombinedTopologyHostMessage::Offer(o)=>o,_=>panic!("expected selected combined offer")};
        assert!(offer.generator_selected());
        assert_eq!(offer.industry_body(),raw.as_slice());
        assert_eq!(IndustryView::decode(&t,9,13,offer.industry_body()).unwrap(),view);
    }
}
