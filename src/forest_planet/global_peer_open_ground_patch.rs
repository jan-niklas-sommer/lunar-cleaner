//! E249 read-only conservative original-geometry terrain candidate for a
//! future explicitly selected far optical route. This is NOT a ray grant,
//! collision owner, action/receipt, shop authorization or native activation.
//! Unknown source/overlap/budget denies a candidate rather than inventing a
//! surface or miss. Live native geometry/animation/actor source lease and
//! one canonical Router revalidation remain mandatory.
use super::{VerifiedOriginalNatureEnvelopes,reviewed_native_motion,
    structures::{VerifiedOriginalStructureEnvelopes,OriginalPlacedStructureEnvelope,
        OriginalStructureIdentity,StructureFamilyEnvelope,frozen_structure_source_bytes}};
use crate::{
    global_coop_adapter::body_pose_from_peer,
    global_decor_render::{DecorBodyPose,nature_species},
    global_extended_owner::ExtendedSessionOwner,
    global_heat::{GroundContact,first_ground_contact,standing_ground_reach},
    global_object_frost::ObjectPresentationStamp,
    global_peer_movement::{GlobalPeerMovement,PeerMovementSource,PeerPoseSnapshot,TrustedPeerCamera},
    global_peer_support::GlobalPeerSupport,
    global_save_adapter::global_save_profile,
    global_session_bridge::{GlobalSessionBridge,SessionRole,standing_scene_eye_height},
    global_world_time::WorldTimeSnapshot,
    layout::{ForestLayout,VegetationId,VillageId},
    preview_economy::{ForestHeatEffect,HeatPulse},
    preview_global_layout::{PatchBasis,PatchBounds,project_vegetation_only},
    preview_world_placements::place_village,
    preview_world_support::{NormalHomebasePlan,SupportedBuilding},
    replica::WorldIdentity,
    terrain::{ForestTerrain,WaterKind},
    transport::{DIRECT_COUNT,GuestEquipment,SessionBinding},
};
use bevy::{math::DVec3,prelude::*};
use std::{collections::{BTreeMap,BTreeSet},sync::Arc};

const MAX_VILLAGES:usize=128; // exact current layout validation
const MAX_BUILDINGS_PER_VILLAGE:usize=4; // actual 3 homes + 1 outbuilding recipe
const MAX_STRUCTURE_ROWS:usize=MAX_VILLAGES*MAX_BUILDINGS_PER_VILLAGE+1;
const MAX_SOURCE_CELLS:usize=128;
const MAX_NATURE_ROWS:usize=2048;
const MAX_DIRECT_REACH_M:f64=60.; // existing canonical ray limit
const BODY_RADIUS_M:f64=0.30; // actual movement/support capsule
const SUPPORT_EPS_M:f64=0.00001;
// Outward broad-query allowance exceeds the actual 0.0001m scene tie;
// never increases reach, payment area or actual ground contact.
const CORRIDOR_PAD_M:f64=0.005;
fn unavailable(reason:&str)->String{format!("actual far terrain optical candidate unavailable: {reason}")}

#[derive(Clone,Debug,PartialEq,Eq)]
struct SelectedOriginalWorld{
    world:WorldIdentity,plan:Vec<u8>,bank_tag:u64,structure_terms:Vec<u8>,
}
fn selected_original_world(bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,
    terrain:&ForestTerrain,layout:&ForestLayout,plan:&NormalHomebasePlan)->Result<SelectedOriginalWorld,String>{
    let (identity,selected,tag)=bridge.hd_network_scene_selection().ok_or_else(||unavailable("selected original HD network absent"))?;
    if bridge.role()!=SessionRole::Host||bridge.fault().is_some()||owner.fault().is_some()
        ||bridge.scene_world_identity()!=Some(identity)||owner.world_identity()!=identity
        ||owner.hd_network_scene_selection()!=Some((selected,tag))
        // This explicitly selected network profile has NO paid placement
        // or mobile industry topology. Never infer absence from a missing
        // render resource or a hidden prop in a differently selected game.
        ||owner.industry().is_some()||owner.fleet_profile().is_some()||owner.station_selection().is_some()
        ||owner.storage_power_enabled()||owner.jetpack_selected()
        ||!plan.matches(terrain,layout)||plan.frozen_selection_bytes().as_slice()!=selected{
        return Err(unavailable("foreign selected original plan/owner or paid topology"));
    }
    let frozen=bridge.profile().identity();
    if frozen.seed!=terrain.seed()||frozen.radius_m.to_bits()!=terrain.radius_m().to_bits()
        ||!layout.matches_terrain(terrain)||bridge.runtime().snow_depth_m().to_bits()!=frozen.nominal_frost_thickness_m.to_bits(){
        return Err(unavailable("foreign actual canonical terrain/layout/snow profile"));
    }
    Ok(SelectedOriginalWorld{world:identity,plan:selected.to_vec(),bank_tag:tag,
        structure_terms:frozen_structure_source_bytes()?})
}
fn original_sources<'a>(world:&'a World,selected:&SelectedOriginalWorld)
    ->Result<(&'a VerifiedOriginalNatureEnvelopes,&'a VerifiedOriginalStructureEnvelopes),String>{
    let bank=world.get_resource::<crate::global_vegetation_icicles::owner_tree_bank::VerifiedOwnerTreeBank>()
        .ok_or_else(||unavailable("actual original HD bank missing"))?;
    if bank.profile_tag()!=Some(selected.bank_tag){return Err(unavailable("actual original HD bank tag changed"));}
    let nature=world.get_resource::<VerifiedOriginalNatureEnvelopes>().filter(|v|v.matches_bank(world))
        .ok_or_else(||unavailable("complete original dynamic nature source absent"))?;
    let structures=world.get_resource::<VerifiedOriginalStructureEnvelopes>().filter(|v|v.matches_bank(world))
        .ok_or_else(||unavailable("complete original structure source absent"))?;
    Ok((nature,structures))
}

// All settlement placement metadata is small and invariant in this
// selected profile. Build incrementally one actual village at a time;
// do not rescan or regenerate all placement candidates for each ray.
pub(crate) struct OriginalWorldStructureBuilder{
    identity:SelectedOriginalWorld,terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>,
    next_village:usize,villages:BTreeSet<VillageId>,rows:Vec<OriginalPlacedStructureEnvelope>,
    families:BTreeMap<&'static str,StructureFamilyEnvelope>,
}
impl OriginalWorldStructureBuilder{
    pub(crate) fn begin(world:&World,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,
        terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>,plan:&NormalHomebasePlan)->Result<Self,String>{
        let identity=selected_original_world(bridge,owner,&terrain,&layout,plan)?;
        let (_,source)=original_sources(world,&identity)?;
        source.max_native_source_radius(world).ok_or_else(||unavailable("original structure source stamps changed"))?;
        if global_save_profile(&terrain,&layout,bridge.runtime().snow_depth_m())?!=*bridge.profile()
            ||layout.villages().len()!=usize::from(layout.settings().village_count)
            ||layout.villages().is_empty()||layout.villages().len()>MAX_VILLAGES{
            return Err(unavailable("canonical world structure count/profile differs"));
        }
        let base=source.normal_base(world,&terrain,&layout,plan,&identity.plan)
            .ok_or_else(||unavailable("actual selected original Base envelope absent"))?;
        if base.identity()!=OriginalStructureIdentity::NormalBase{return Err(unavailable("foreign original Base identity"));}
        let family=source.family(world,"normal-original-base")
            .ok_or_else(||unavailable("actual selected original Base source absent"))?;
        Ok(Self{identity,terrain,layout,next_village:0,villages:BTreeSet::new(),rows:vec![base],
            families:BTreeMap::from([("normal-original-base",family)])})
    }
    pub(crate) fn remaining(&self)->usize{self.layout.villages().len()-self.next_village}
    /// Each step publishes only one full canonical village; an empty real
    /// placement remains an explicit visited village, never an omitted
    /// invalid/pending village. No ECS entities, mesh copies or second
    /// movement model.
    pub(crate) fn step(&mut self,world:&World,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,
        plan:&NormalHomebasePlan)->Result<bool,String>{
        if selected_original_world(bridge,owner,&self.terrain,&self.layout,plan)?!=self.identity{
            return Err(unavailable("selected structure world changed during preparation"));
        }
        let (_,source)=original_sources(world,&self.identity)?;
        let Some(anchor)=self.layout.villages().get(self.next_village)else{return Ok(false);};
        if self.villages.contains(&anchor.id){return Err(unavailable("duplicate canonical village identity"));}
        let placed=place_village(&self.layout,&self.terrain,anchor.id)?;
        if placed.seed!=self.layout.seed()||placed.village!=anchor.id
            ||placed.buildings.len()>MAX_BUILDINGS_PER_VILLAGE{
            return Err(unavailable("foreign/incomplete actual village placement"));
        }
        let mut rows=Vec::new();let mut families=self.families.clone();let mut ids=BTreeSet::new();
        for b in &placed.buildings{
            if b.id.seed!=self.layout.seed()||b.id.village!=anchor.id||!ids.insert(b.id){
                return Err(unavailable("foreign or duplicate canonical building id"));
            }
            // Same constructor as actual WorldSupport::load, including real
            // foundation lift and generated approach-step cuboids.
            let supported=SupportedBuilding::new(&self.terrain,b)?;
            let family=source.family(world,supported.model).ok_or_else(||unavailable("actual original building source absent"))?;
            if families.get(supported.model).is_some_and(|old|*old!=family){
                return Err(unavailable("original building source changed during placement"));
            }
            families.insert(supported.model,family);
            let row=source.village(world,&supported).ok_or_else(||unavailable("actual original building/approach envelope absent"))?;
            if row.identity()!=OriginalStructureIdentity::Village(b.id){return Err(unavailable("foreign placed original structure"));}
            rows.push(row);
        }
        if self.rows.len().checked_add(rows.len()).is_none_or(|n|n>MAX_STRUCTURE_ROWS){
            return Err(unavailable("canonical structure metadata budget exceeded"));
        }
        self.rows.extend(rows);self.families=families;self.villages.insert(anchor.id);self.next_village+=1;
        Ok(true)
    }
    pub(crate) fn finish(self,world:&World,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,
        plan:&NormalHomebasePlan)->Result<OriginalWorldStructureIndex,String>{
        if self.remaining()!=0||self.villages.len()!=self.layout.villages().len()
            ||selected_original_world(bridge,owner,&self.terrain,&self.layout,plan)?!=self.identity{
            return Err(unavailable("complete actual canonical structure world required"));
        }
        let index=OriginalWorldStructureIndex{identity:self.identity,terrain:self.terrain,layout:self.layout,
            villages:self.villages,rows:self.rows,families:self.families};
        index.check_current(world,bridge,owner,&index.terrain,&index.layout,plan)?;
        Ok(index)
    }
}
/// Exact whole-world placement metadata only: at most 513 conservative
/// original spheres, one copy, no mutable terrain/scene state. No canonical
/// placement scan on each accepted camera read.
#[derive(Resource)]
pub(crate) struct OriginalWorldStructureIndex{
    identity:SelectedOriginalWorld,terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>,
    villages:BTreeSet<VillageId>,rows:Vec<OriginalPlacedStructureEnvelope>,
    families:BTreeMap<&'static str,StructureFamilyEnvelope>,
}
impl OriginalWorldStructureIndex{
    fn check_current(&self,world:&World,bridge:&GlobalSessionBridge,owner:&ExtendedSessionOwner,
        terrain:&Arc<ForestTerrain>,layout:&Arc<ForestLayout>,plan:&NormalHomebasePlan)->Result<(),String>{
        if !Arc::ptr_eq(&self.terrain,terrain)||!Arc::ptr_eq(&self.layout,layout)
            ||selected_original_world(bridge,owner,terrain,layout,plan)?!=self.identity
            ||self.villages.len()!=layout.villages().len()||self.rows.len()>MAX_STRUCTURE_ROWS{
            return Err(unavailable("foreign actual original structure world index"));
        }
        let (_,source)=original_sources(world,&self.identity)?;
        // Reconfirm the complete source closure and actual per-family
        // metadata, rather than a naked pointer/manifest/old stored radius.
        source.max_native_source_radius(world).ok_or_else(||unavailable("original structure source stamps changed"))?;
        if self.families.iter().any(|(model,old)|source.family(world,model)!=Some(*old)){
            return Err(unavailable("original placed structure source envelopes changed"));
        }
        Ok(())
    }
    pub(crate) fn village_count(&self)->usize{self.villages.len()}
    pub(crate) fn structure_count(&self)->usize{self.rows.len()}
}

#[derive(Clone,Copy,Debug,PartialEq)]
struct Sphere{center:DVec3,radius_m:f64}
impl Sphere{
    fn new(center:DVec3,radius_m:f64)->Option<Self>{
        (center.is_finite()&&center.length_squared()>0.&&radius_m.is_finite()&&radius_m>0.)
            .then_some(Self{center,radius_m})
    }
    // Closed conservative exclusion. The extra radius belongs only to a
    // potential optical tie/standing body volume, never to melt reach.
    fn overlaps(self,a:DVec3,b:DVec3,extra:f64)->Option<bool>{
        if !a.is_finite()||!b.is_finite()||!extra.is_finite()||extra<0.{return None;}
        let local=a-self.center;let segment=b-a;let length=segment.length_squared();
        if !length.is_finite(){return None;}
        let t=if length>0.{(-local.dot(segment)/length).clamp(0.,1.)}else{0.};
        let distance=(local+segment*t).length();
        let limit=(self.radius_m+extra+CORRIDOR_PAD_M).next_up();
        if !distance.is_finite()||!limit.is_finite(){return None;}
        Some(distance<=limit)
    }
}
struct NatureRow{id:VegetationId,sphere:Sphere}

/// Post-physics authenticated read. Exact camera originates from the one
/// actual movement owner and its checked current canonical structure union.
/// Never accept a raw guest camera, reach, dt, claimed selected tool or old
/// render position. This token has no heat/cadence/wallet authority.
struct PeerOpticalRead{
    source_owner:PeerMovementSource,binding:SessionBinding,pose:PeerPoseSnapshot,aim:TrustedPeerCamera,
    equipment:GuestEquipment,tool_index:usize,pulse:HeatPulse,
    source:u64,marks:ObjectPresentationStamp,time:WorldTimeSnapshot,
    host_foot:DVec3,host_body:Sphere,
}
impl PeerOpticalRead{
    fn current(bridge:&GlobalSessionBridge,movement:&GlobalPeerMovement,support:&GlobalPeerSupport,
        identity:&SelectedOriginalWorld,terrain:&ForestTerrain,layout:&ForestLayout,
        plan:&NormalHomebasePlan,binding:SessionBinding)->Result<Self,String>{
        if bridge.hd_network_quarantined()||bridge.fault().is_some()||binding.world!=identity.world
            ||binding.peer!=crate::preview_coop::GUEST_PEER||movement.active_count()!=1
            ||!support.matches_normal_source(identity.world,terrain,layout,movement,plan){
            return Err(unavailable("actual authenticated post-peer movement/support owner absent"));
        }
        let aim=movement.camera_for_aim(binding).ok_or_else(||unavailable("no current authenticated peer camera"))?;
        let camera=movement.validate_camera_witness(aim).ok_or_else(||unavailable("stale authenticated peer camera"))?;
        let actual=movement.support_read(binding).map_err(|e|format!("actual peer support read: {e:?}"))?;
        let pose=actual.snapshot();
        if !actual.pose_valid()||actual.owner_tick()!=movement.last_tick()||pose.binding!=binding
            ||pose.simulated_tick!=Some(aim.host_tick())||pose.accepted_through!=aim.simulated_through()
            ||pose.simulated_through!=aim.simulated_through()||pose.camera!=camera
            ||!pose.foot_body.is_finite()||!camera.origin_body.is_finite()
            ||!camera.forward.is_finite()||(camera.forward.length_squared()-1.).abs()>1e-8{
            return Err(unavailable("actual post-step peer camera/body/frontier differs"));
        }
        support.support_for(movement,binding,pose.direction)?;
        // First future far lane only authenticated V9 exact direct-tool
        // selection. No unopted Hauch fallback or configured delayed token.
        let equipment=bridge.host_guest_equipment(binding).ok_or_else(||unavailable("authenticated direct equipment selection absent"))?;
        let tool_index=usize::from(equipment.index);
        let economy=bridge.economy().ok_or_else(||unavailable("actual Host economy absent"))?;
        let t=economy.tools().get(tool_index).ok_or_else(||unavailable("actual equipped direct tool absent"))?;
        let (pulse,_)=economy.server_pulse_profile(tool_index).ok_or_else(||unavailable("actual owned direct pulse unsupported"))?;
        if economy.sandbox()||tool_index>=DIRECT_COUNT||!matches!(&t.effect,ForestHeatEffect::Direct)
            ||pulse.reach_m.to_bits()!=t.reach_m.to_bits()||!pulse.budget_m2.is_finite()||pulse.budget_m2<=0.
            ||!pulse.radius_m.is_finite()||pulse.radius_m<=0.||!pulse.reach_m.is_finite()
            ||pulse.reach_m<=0.||f64::from(pulse.reach_m)>MAX_DIRECT_REACH_M{
            return Err(unavailable("configured/foreign direct optical terms"));
        }
        let source=bridge.source_sequence().ok_or_else(||unavailable("actual Host Frost frontier missing"))?;
        let marks=bridge.confirmed_object_read().and_then(|m|m.presentation_stamp()).filter(|s|s.generation==0)
            .ok_or_else(||unavailable("actual canonical object marks absent"))?;
        let time=bridge.confirmed_world_time().ok_or_else(||unavailable("actual Host time frontier absent"))?;
        time.validate(identity.world.profile).map_err(str::to_string)?;
        let frost=bridge.surface().ok_or_else(||unavailable("actual Host Frost surface absent"))?;
        if frost.radius_m().to_bits()!=terrain.radius_m().to_bits(){return Err(unavailable("foreign canonical Frost radius"));}
        // Exactly two current owner bodies, not an arbitrary scene/camera
        // estimate. Broad sphere encloses the other Host physical capsule;
        // future native live source gate must separately certify the
        // original actor/held-art contact registration (no paid vehicles).
        let host=bridge.runtime().movement();
        let host_foot=host.foot_body();let up=host_foot.try_normalize().ok_or_else(||unavailable("actual other Host body missing"))?;
        let h=bridge.runtime().settings().stand_body_m;
        if !h.is_finite()||h<=2.*BODY_RADIUS_M{return Err(unavailable("actual Host body terms invalid"));}
        let host_body=Sphere::new(host_foot+up*(h*0.5),(h*0.5+BODY_RADIUS_M).next_up())
            .ok_or_else(||unavailable("actual other Host capsule bounds invalid"))?;
        Ok(Self{source_owner:movement.support_source(),binding,pose,aim,equipment,tool_index,pulse,
            source,marks,time,host_foot,host_body})
    }
    fn same_current(&self,bridge:&GlobalSessionBridge,movement:&GlobalPeerMovement,support:&GlobalPeerSupport,
        identity:&SelectedOriginalWorld,terrain:&ForestTerrain,layout:&ForestLayout,plan:&NormalHomebasePlan)->bool{
        if !movement.matches_support_source(&self.source_owner){return false;}
        Self::current(bridge,movement,support,identity,terrain,layout,plan,self.binding).is_ok_and(|n|
            n.binding==self.binding&&n.pose==self.pose&&n.aim==self.aim&&n.equipment==self.equipment
            &&n.tool_index==self.tool_index&&n.pulse==self.pulse&&n.source==self.source
            &&n.marks==self.marks&&n.time==self.time&&n.host_foot==self.host_foot&&n.host_body==self.host_body)
    }
}

/// One bounded exact current post-peer read of all canonical nature anchors
/// that could intersect ANY part of its actual tool/standing/body envelope.
/// Structure metadata is already the complete deterministic world index.
/// The patch borrows actual immutable current source/terrain/authority; no
/// stale sight lease can be retained across a mutation or a replacement.
pub(crate) struct OriginalPeerOpticalPatch<'a>{
    world:&'a World,bridge:&'a GlobalSessionBridge,owner:&'a ExtendedSessionOwner,
    movement:&'a GlobalPeerMovement,support:&'a GlobalPeerSupport,
    terrain:&'a Arc<ForestTerrain>,layout:&'a Arc<ForestLayout>,plan:&'a NormalHomebasePlan,
    structures:&'a OriginalWorldStructureIndex,identity:SelectedOriginalWorld,
    read:PeerOpticalRead,nature:Vec<NatureRow>,reach_cap_m:f64,authored_animation_present:bool,
}
impl<'a> OriginalPeerOpticalPatch<'a>{
    pub(crate) fn prepare(world:&'a World,bridge:&'a GlobalSessionBridge,owner:&'a ExtendedSessionOwner,
        movement:&'a GlobalPeerMovement,support:&'a GlobalPeerSupport,binding:SessionBinding,
        terrain:&'a Arc<ForestTerrain>,layout:&'a Arc<ForestLayout>,plan:&'a NormalHomebasePlan,
        structures:&'a OriginalWorldStructureIndex)->Result<Self,String>{
        reviewed_native_motion()?;
        let identity=selected_original_world(bridge,owner,terrain,layout,plan)?;
        structures.check_current(world,bridge,owner,terrain,layout,plan)?;
        let (source,_)=original_sources(world,&identity)?;
        let read=PeerOpticalRead::current(bridge,movement,support,&identity,terrain,layout,plan,binding)?;
        let camera=read.aim.pose();
        let tool=bridge.economy().and_then(|e|e.tools().get(read.tool_index))
            .ok_or_else(||unavailable("actual equipped tool disappeared"))?;
        // Potential standing extension uses the exact existing term only to
        // *select a complete patch*. Actual eye eligibility is verified
        // separately below against the full canonical geometry.
        let eye_distance=read.pose.foot_body.distance(camera.origin_body);
        let max_eye=bridge.runtime().settings().stand_eye_m.max(eye_distance);
        let reach_cap_m=standing_ground_reach(&tool.id,f64::from(read.pulse.reach_m),max_eye,camera.origin_body,camera.forward)
            .max(f64::from(read.pulse.reach_m));
        if !max_eye.is_finite()||max_eye<=0.||!reach_cap_m.is_finite()||reach_cap_m<=0.||reach_cap_m>MAX_DIRECT_REACH_M{
            return Err(unavailable("actual direct/standing reach bound invalid"));
        }
        let max_nature=source.max_scaled_native_radius(world).ok_or_else(||unavailable("complete original nature source stamps absent"))?;
        let minimum_ground=(terrain.radius_m()+terrain.settings().elevation_bounds_m().0).next_down();
        let rho=minimum_ground.min(camera.origin_body.length()).next_down();
        let body_reach=eye_distance+bridge.runtime().settings().stand_body_m+BODY_RADIUS_M;
        let extent=(reach_cap_m.max(body_reach)+max_nature+4.*CORRIDOR_PAD_M).next_up();
        // If a sphere about an actual terrain anchor could touch the query,
        // its centre lies within extent of the true camera. Unit-vector chord
        // difference <= 2*extent/min(radius); 2 asin(extent/rho) is therefore
        // a conservative angular cap, including poles/seams and curvature.
        // Gnomonic square contains this entire cap, never a clipped prefix.
        let ratio=(extent/rho).next_up();
        if !rho.is_finite()||rho<=0.||!ratio.is_finite()||!(0.0..0.25).contains(&ratio){
            return Err(unavailable("complete original optical anchor cap exceeds safe chart"));
        }
        let theta=(2.*ratio.asin()).next_up();
        let half=(terrain.radius_m()*theta.tan()+CORRIDOR_PAD_M).next_up();
        let basis=PatchBasis::new(camera.origin_body,terrain.radius_m()).ok_or_else(||unavailable("actual optical basis invalid"))?;
        let bounds=PatchBounds::symmetric(half).ok_or_else(||unavailable("actual original optical patch bounds invalid"))?;
        let anchors=project_vegetation_only(layout,terrain,basis,bounds,MAX_SOURCE_CELLS,MAX_NATURE_ROWS)?;
        let mut families=BTreeMap::new();let mut nature=Vec::with_capacity(anchors.len());let mut animated=false;
        for anchor in anchors{
            let species=nature_species(&anchor);
            let family=if let Some(row)=families.get(species.stem){*row}else{
                let row=source.family(world,species.stem).ok_or_else(||unavailable("actual original selected vegetation family absent"))?;
                families.insert(species.stem,row);row
            };
            let pose=DecorBodyPose::plant(&anchor,terrain)?;
            if pose.scale!=Vec3::splat(pose.scale.x)||!pose.scale.is_finite()||pose.scale.x<=0.
                ||pose.origin!=anchor.ground_position{
                return Err(unavailable("foreign actual canonical vegetation anchor/scale"));
            }
            let radius=family.native_radius_for_scale(pose.scale.x).ok_or_else(||unavailable("actual original dynamic vegetation envelope absent"))?;
            if radius>max_nature{return Err(unavailable("actual original family exceeds complete anchor selection bound"));}
            let sphere=Sphere::new(pose.origin,radius).ok_or_else(||unavailable("actual original vegetation sphere invalid"))?;
            animated|=family.authored_animation_present();
            nature.push(NatureRow{id:anchor.id,sphere});
        }
        if nature.len()>MAX_NATURE_ROWS||nature.windows(2).any(|p|p[0].id>=p[1].id){
            return Err(unavailable("incomplete or duplicate original optical nature patch"));
        }
        // Source clips are recorded, not silently presumed inactive.
        animated|=structures.rows.iter().any(|r|r.authored_animation_present());
        Ok(Self{world,bridge,owner,movement,support,terrain,layout,plan,structures,identity,read,
            nature,reach_cap_m,authored_animation_present:animated})
    }
    pub(crate) fn nature_count(&self)->usize{self.nature.len()}
    fn overlaps(&self,a:DVec3,b:DVec3,extra:f64)->Option<bool>{
        if self.read.host_body.overlaps(a,b,extra)?{return Some(true);}
        for row in &self.nature{if row.sphere.overlaps(a,b,extra)?{return Some(true);}}
        for row in &self.structures.rows{
            if Sphere::new(row.center(),row.radius_m())?.overlaps(a,b,extra)?{return Some(true);}
        }
        Some(false)
    }
    /// Conditional positive terrain candidate only. It demonstrates no
    /// overlap with the complete original geometry exclusion envelopes
    /// under the reviewed fixed-motion contract, not actual live optical
    /// authority. The native generation/animation/contact registration and
    /// authenticated canonical consume revalidation remain separate gates.
    pub(crate) fn terrain_candidate(&self)->Result<PositiveTerrainCorridorRead<'_,'a>,String>{
        if selected_original_world(self.bridge,self.owner,self.terrain,self.layout,self.plan)?!=self.identity
            ||!self.read.same_current(self.bridge,self.movement,self.support,&self.identity,self.terrain,self.layout,self.plan){
            return Err(unavailable("actual post-peer source/body/equipment changed"));
        }
        let _=original_sources(self.world,&self.identity)?;
        let camera=self.read.aim.pose();let pose=self.read.pose;
        let union=self.support.support_for(self.movement,self.read.binding,pose.direction)?;
        let body=body_pose_from_peer(&pose);
        let stand_eye_m=standing_scene_eye_height(self.terrain,union,&body,self.bridge.runtime().settings().stand_body_m,
            |foot,h|{
                let Some(up)=foot.try_normalize()else{return true;};
                self.overlaps(foot,foot+up*h,BODY_RADIUS_M)!=Some(false)
            });
        let t=self.bridge.economy().and_then(|e|e.tools().get(self.read.tool_index))
            .ok_or_else(||unavailable("actual equipped direct tool absent"))?;
        let reach=standing_ground_reach(&t.id,f64::from(self.read.pulse.reach_m),stand_eye_m,camera.origin_body,camera.forward);
        if !reach.is_finite()||reach<=0.||reach>self.reach_cap_m||reach>MAX_DIRECT_REACH_M{
            return Err(unavailable("actual current direct reach outside prepared patch"));
        }
        let frost=self.bridge.surface().ok_or_else(||unavailable("actual Host Frost absent"))?;
        let contact=first_ground_contact(self.terrain,frost,self.bridge.runtime().snow_depth_m(),camera.origin_body,camera.forward,reach,None)
            .ok_or_else(||unavailable("no canonical positive ground crossing"))?;
        if !contact.distance_m.is_finite()||contact.distance_m<=0.||contact.distance_m>reach
            ||!contact.point.is_finite()||frost.frost_at(contact.direction).is_none_or(|v|v==0)
            ||self.terrain.sample(contact.direction).is_none_or(|t|t.water!=WaterKind::Dry)
            ||(camera.origin_body+camera.forward*contact.distance_m).distance(contact.point)>CORRIDOR_PAD_M{
            return Err(unavailable("actual canonical crossing is exposed/invalid/non-dry/foreign"));
        }
        // Test the whole closed segment, including the canonical endpoint
        // and conservative tie allowance. A possible original receiver or
        // wall is simply unavailable here; never label it a hit/miss.
        if self.overlaps(camera.origin_body,contact.point,0.)!=Some(false){
            return Err(unavailable("possible original nature/structure/other-body overlap"));
        }
        Ok(PositiveTerrainCorridorRead{patch:self,contact,reach_m:reach,standing_eye_m:stand_eye_m})
    }
}
/// Borrowed conditional terrain-only proof. No public raw constructor, no
/// conversion to RoutedHeatContact, no use as current native sight/cadence.
pub(crate) struct PositiveTerrainCorridorRead<'p,'src>{
    patch:&'p OriginalPeerOpticalPatch<'src>,contact:GroundContact,reach_m:f64,standing_eye_m:f64,
}
impl PositiveTerrainCorridorRead<'_,'_>{
    pub(crate) fn binding(&self)->SessionBinding{self.patch.read.binding}
    pub(crate) fn peer_pose(&self)->PeerPoseSnapshot{self.patch.read.pose}
    pub(crate) fn source_sequence(&self)->u64{self.patch.read.source}
    pub(crate) fn object_stamp(&self)->ObjectPresentationStamp{self.patch.read.marks}
    pub(crate) fn time(&self)->WorldTimeSnapshot{self.patch.read.time}
    pub(crate) fn equipment(&self)->GuestEquipment{self.patch.read.equipment}
    pub(crate) fn pulse(&self)->HeatPulse{self.patch.read.pulse}
    pub(crate) fn contact(&self)->GroundContact{self.contact}
    pub(crate) fn reach_m(&self)->f64{self.reach_m}
    pub(crate) fn standing_eye_m(&self)->f64{self.standing_eye_m}
    /// May not infer inactivity from a source graph (even a far unloaded
    /// source). Explicit live selected native motion gate remains mandatory.
    pub(crate) fn authored_animation_present(&self)->bool{self.patch.authored_animation_present}
}
