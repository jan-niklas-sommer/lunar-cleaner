//! E249 spherical-only adapter to the authoritative scoped Forest transport.
//! LocalOnly remains default; TrustedLan is an explicit caller choice. Exactly one host FrostHost and one host ForestEconomy own thaw,
//! receipts and purchases. The guest sees only its existing FrostGuest replica.
//! No legacy game, no extra terrain state or predicted guest payout.
//!
//! Host-side poses MUST come from actual trusted GlobalMovement/scene queries,
//! never from a guest's supplied target direction. Current transport carries
//! heat and authenticated input intents plus opt-in host-authored pose evidence;
//! no guest wallet/purchase or pose authority.
use crate::{
    global_checkpoint::global_checkpoint_network_profile,
    global_decor_stream::DecorId,
    global_heat::{GroundContact, first_ground_contact, first_ground_contact_checked, standing_ground_reach},
    global_movement::{CameraPose, GlobalMovement, MovementInput, MovementSettings},
    global_object_frost::{ObjectFrostContact, ObjectMarkEntry, ObjectMarkSnapshot, ObjectSurface},
    global_peer_movement::{GlobalPeerMovement, HostSpawn, PeerMovementIntent, PeerPoseSnapshot},
    global_save_adapter::{GlobalSaveProfile, LoadedGlobal, capture_global},
    layout::{VegetationId, VillageId},
    preview_coop::{
        AcceptedConfiguredActivation, AcceptedConfiguredPulse, AcceptedObjectPulse, GUEST_PEER, GuestEvent, HOST_PEER, HeatRouteKind, HostAction,
        HostEvent, JoinTicket, PeerAim, PreviewCoopGuest, PreviewCoopHost, RoutedHostHeat,DirectActionRead,ConfiguredGuestRead,
        RoutedPeerAim, TransportScope, fresh_world,
    },
    preview_economy::{ForestEconomy, ForestHeatEffect, ForestTool,HeatPulse,ResearchHeatFactors},
    preview_story::StorySettings,
    preview_world_placements::PlacementId,
    preview_world_support::WorldSupport,
    replica::{FrostHost, ReplicaDelta, ReplicaSnapshot, WorldIdentity},
    save::{ForestSave, ForestWallet, ForestWorldIdentity, FrozenTerrainSettings},
    terrain::ForestTerrain,
    thaw::{BeforeTiles, FINE_FROST_VERSION, FrostSurface, FrostTileKey},
    transport::{
        BodyPose, GuestMovementIntent, HostPoseSnapshot,FleetPoseFrame,FleetRigPose,FleetWireLimits,
        FrozenTierTerms,FleetTier,HostPresence, MAX_OBJECT_WIRE_EDITS,
        MAX_OBJECT_WIRE_MARKS, ObjectWireDelta, ObjectWireEdit, ObjectWireId, ObjectWireMark,
        ObjectWireSnapshot, SessionBinding,ActionHint,ActionRay,ActionContact,DirectNoContact,
        GuestEquipment,EquipmentSnapshot,EquipmentOrderKind,EquipmentOrder,DIRECT_COUNT,EQUIPMENT_IDS,
        ConfiguredLifecycle,ConfiguredClock,RemoteHostToolEquipment,RemoteHostToolStamp,RemoteHostToolEvent,
    },
};
use bevy::{
    math::DVec3,
    prelude::{Resource, Vec3},
};
use std::{collections::BTreeSet, net::SocketAddrV4, sync::Arc};
/// Narrow borrow of the one actual normal-world economy. Native typed
/// ledger code can check proven terms and debit, but cannot mint income,
/// change selected equipment, thaw cells or extract mutable wallet ownership.
pub(crate) struct ExternalWalletDebit<'a> { economy: &'a mut ForestEconomy, world:WorldIdentity }
impl<'a> ExternalWalletDebit<'a> {
    pub(crate) fn new(economy:&'a mut ForestEconomy,world:WorldIdentity)->Result<Self,String> {
        if economy.sandbox() || world.epoch==0 || world.profile==0 { return Err("extended debit unavailable in sandbox".into()); }
        Ok(Self{economy,world})
    }
    pub(crate) fn world_identity(&self)->WorldIdentity { self.world }
    pub(crate) fn economy(&self)->&ForestEconomy { self.economy }
    pub(crate) fn debit_checked(&mut self,cost:f64)->Result<(),String> {
        let before=self.economy.persistence_terms().2;
        if !cost.is_finite() || cost<=0.0 || !(before+cost).is_finite() || before+cost<=before {
            return Err("invalid or unrepresentable external debit".into());
        }
        self.economy.pay_vehicle(cost)
    }
}

// Same maximum accepted local simulated frame dt as the playable globe. A
// suspended/slow render frame cannot invent a large network heat cooldown.
const MAX_FRAME_SECONDS: f64 = 0.20;

/// Stable negotiated world/economy configuration fingerprint. This is a
/// compatibility check, not an authentication hash or substitute for the
/// private JoinTicket. Include the actual globally frozen recipe identity,
/// not the old tangent-patch recipe or a caller's arbitrary integer label.
fn profile_id(profile: &GlobalSaveProfile, economy: &ForestEconomy) -> Result<u64, String> {
    let world=profile.identity();
    world.validate()?;
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    let mut add = |bytes: &[u8]| {
        for &b in bytes {
            h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    };
    add(b"ForestGlobalCoopV1\0");
    add(&profile.face_resolution().to_le_bytes());
    add(&FINE_FROST_VERSION.to_le_bytes());
    add(&postcard::to_stdvec(world).map_err(|e| format!("global coop profile: {e}"))?);
    let (start, rate, _) = economy.persistence_terms();
    add(&[u8::from(economy.sandbox())]);
    add(&start.to_bits().to_le_bytes());
    add(&rate.to_bits().to_le_bytes());
    for t in economy.tools() {
        add(t.id.as_bytes());
        add(&[0]);
        add(&t.price.to_bits().to_le_bytes());
        add(&t.area_per_s.to_bits().to_le_bytes());
        add(&t.reach_m.to_bits().to_le_bytes());
        add(&t.pulse_s.to_bits().to_le_bytes());
        add(&[u8::from(t.width_m.is_some())]);
        add(&t.width_m.map(f32::to_bits).unwrap_or(0).to_le_bytes());
        add(&[u8::from(t.supported)]);
        if t.supported {
            if let ForestHeatEffect::Configured(effect)=&t.effect {
                add(b"ConfiguredHeatV1\0");
                add(effect.profile_id.as_bytes());
                add(&[0]);
                add(&effect.area_per_activation_m2.to_bits().to_le_bytes());
                add(&effect.visual_travel_m_per_s.to_bits().to_le_bytes());
                if let Some((_,interval))=t.configured_heat_terms(){add(&interval.to_bits().to_le_bytes());}
            }
        }
    }
    if h == 0 {
        return Err("zero global coop profile fingerprint".into());
    }
    Ok(h)
}

/// Retain the five original finite frozen wire inputs solely so a separately
/// selected storage/network identity can revalidate and rebind the same V6
/// limits to its newly computed digest. Exact bits preserve the equality law;
/// no derived visual span is reconstructed into guessed original terms.
#[derive(Clone,Debug,PartialEq,Eq)]
struct FrozenFleetWireInputs{radius_bits:u64,tiers:[(FleetTier,bool,[u64;10],Option<[u64;4]>);5]}
impl FrozenFleetWireInputs{
    fn new(radius:f64,terms:[FrozenTierTerms;5])->Self{
        Self{radius_bits:radius.to_bits(),tiers:terms.map(|p|(p.tier,p.can_heat,[p.travel_speed_m_s,p.max_altitude_m,
            p.capacity_kwh,p.width_m,p.aim_m,p.front_fan_m,p.front_lead_m,p.front_z_m,p.aux_y_m,p.aux_z_m].map(f64::to_bits),p.cessna_flight.map(|v|v.map(f64::to_bits))))}
    }
    fn rebound(&self,digest:u64)->Result<FleetWireLimits,String>{
        let terms=self.tiers.map(|(tier,can_heat,bits,plane)|{
            let [travel_speed_m_s,max_altitude_m,capacity_kwh,width_m,aim_m,front_fan_m,front_lead_m,front_z_m,aux_y_m,aux_z_m]=bits.map(f64::from_bits);
            FrozenTierTerms{tier,travel_speed_m_s,max_altitude_m,capacity_kwh,can_heat,width_m,aim_m,front_fan_m,front_lead_m,front_z_m,aux_y_m,aux_z_m,cessna_flight:plane.map(|v|v.map(f64::from_bits))}
        });
        FleetWireLimits::from_frozen_terms(digest,f64::from_bits(self.radius_bits),terms)
    }
}
/// Opaque computed extended identity; no constructor accepts a purported
/// numeric extended hash. The native schema-3 module supplies its already
/// validated typed FrozenBindings bytes. This keeps old standalone examples
/// independent of fleet/industry module declarations.
#[derive(Clone,Debug,PartialEq,Eq)]
pub(crate) struct ExtendedProfileIdentity { base:u64, digest:u64, world_time:bool, configured_heat:bool,research:bool,industry:bool,
    compact_snapshot_version:u16,requires_compact_frost:bool,
    fleet_limits:Option<FleetWireLimits>,fleet_wire_inputs:Option<FrozenFleetWireInputs>,
    normal_scene:bool,compact_solo_storage:bool,compact_network_storage:bool,jetpack_solo:bool,industry_topology_v15:bool,
    hd_network_scene:Option<HdNetworkSceneIdentity>,paged_ground:bool }
/// Exact independently verified original plan and HD bank readback. The
/// salted token remains distinct from local NormalSolo and V15 industry.
#[derive(Clone,Debug,PartialEq,Eq)]
struct HdNetworkSceneIdentity{plan:Vec<u8>,tree_profile:u64,combined:Option<HdCombinedNetworkTerms>}
/// Exact independently verified original source contracts. No mutable
/// station stage, vehicle ownership, reserve, rank or building enters this.
#[derive(Clone,Debug,PartialEq,Eq)]
struct HdCombinedNetworkTerms{scene:Vec<u8>,station:Vec<u8>,jetpack:Vec<u8>,generator:Option<Vec<u8>>,local_split:bool}
impl ExtendedProfileIdentity {
    pub(crate) fn from_validated_frozen_terms(
        profile:&GlobalSaveProfile, economy:&ForestEconomy, settings:&StorySettings,
        industry:Option<&[u8]>, research:Option<&[u8]>, fleet:Option<&[u8]>,
        progress_stats:bool, world_time:bool,configured_heat:bool,fleet_wire_terms:Option<[FrozenTierTerms;5]>,
    )->Result<Self,String> {
        let research_enabled=research.is_some();
        if economy.sandbox() || economy.configured_heat_enabled()!=configured_heat
            || (!research_enabled&&economy.research_heat_factors()!=ResearchHeatFactors::default())
            || fleet.is_some()!=fleet_wire_terms.is_some()
            || ((industry.is_some() || fleet.is_some() || progress_stats || configured_heat) && !world_time) {
            return Err("invalid normal extended authority capabilities".into());
        }
        let base=global_checkpoint_network_profile(profile,economy,settings)?;
        let mut bytes=b"ForestSurfaceV1/extended-checkpoint-profile-v3\0".to_vec();
        bytes.extend(base.to_le_bytes());
        for block in [industry,research,fleet] {
            if let Some(block)=block {
                if block.is_empty() || block.len()>4*1024*1024 { return Err("invalid frozen extended terms".into()); }
                bytes.push(1); bytes.extend((block.len() as u64).to_le_bytes()); bytes.extend(block);
            } else { bytes.push(0); }
        }
        bytes.push(u8::from(progress_stats)); bytes.push(u8::from(world_time));
        if configured_heat {bytes.extend(b"ExplicitConfiguredHeatCapabilityV2\0");}
        // New actual effect semantics only for explicitly selected research.
        // Purchased levels and derived dynamic factors never enter the hash.
        if research_enabled {bytes.extend(b"ExplicitPaidResearchHeatRouteV1\0");}
        let digest=bytes.iter().fold(0xcbf2_9ce4_8422_2325u64,|h,&b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==0 {return Err("zero extended authority profile".into());}
        // The native schema-3 typed caller derives limits from exactly the
        // same real immutable FleetProfiles as the already hashed fleet bytes.
        // Presentation adds no new hash terms or dynamic ownership/clock.
        let fleet_wire_inputs=fleet_wire_terms.map(|terms|FrozenFleetWireInputs::new(profile.identity().radius_m,terms));
        let fleet_limits=fleet_wire_inputs.as_ref().map(|inputs|inputs.rebound(digest)).transpose()?;
        Ok(Self{base,digest,world_time,configured_heat,research:research_enabled,industry:industry.is_some(),
            compact_snapshot_version:profile.compact_snapshot_version(),requires_compact_frost:profile.requires_compact_frost(),fleet_limits,fleet_wire_inputs,
            normal_scene:false,compact_solo_storage:false,compact_network_storage:false,jetpack_solo:false,industry_topology_v15:false,hd_network_scene:None,paged_ground:false})
    }
    /// Only the explicit native selected Solo profile extends a fully
    /// validated existing immutable token with its distinct normal scene
    /// contract. No bytes change in historical/absent selection; no second
    /// network protocol or guessed profile identifier is introduced.
    pub(crate) fn with_normal_scene(mut self,scene_terms:&[u8])->Result<Self,String>{
        if self.compact_solo_storage||self.compact_network_storage||self.normal_scene||self.jetpack_solo||!self.world_time||!self.research||self.fleet_limits.is_some()
            ||scene_terms.is_empty()||scene_terms.len()>16*1024{
            return Err("invalid explicit normal Solo scene terms".into());
        }
        let len=(scene_terms.len() as u32).to_le_bytes();
        let old=self.digest;
        let digest=b"ExplicitNormalForestSceneV1\0".iter().copied().chain(len).chain(scene_terms.iter().copied())
            .fold(old,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==0||digest==old{return Err("invalid normal scene authority fingerprint".into());}
        self.digest=digest;self.normal_scene=true;Ok(self)
    }
    /// Separate explicit new paid station capability. The original selected
    /// tools-only normal profile above is byte-for-byte unchanged. Typed
    /// caller validates the actual Fleet/Engineering profile and its exact
    /// original Homebase/station source terms before minting this token.
    /// Solo cannot publish the base Fleet wire limits under a new digest;
    /// the distinct normal-scene flag rejects every network constructor.
    pub(crate) fn with_normal_station_scene(mut self,scene_terms:&[u8],station_terms:&[u8])->Result<Self,String>{
        if self.compact_solo_storage||self.compact_network_storage||self.normal_scene||self.jetpack_solo||!self.world_time||!self.research||self.fleet_limits.is_none()
            ||scene_terms.is_empty()||scene_terms.len()>16*1024
            ||station_terms.is_empty()||station_terms.len()>128*1024{
            return Err("invalid explicit normal Solo station terms".into());
        }
        let old=self.digest;
        let digest=b"ExplicitNormalForestStationV1\0".iter().copied()
            .chain((scene_terms.len() as u32).to_le_bytes()).chain(scene_terms.iter().copied())
            .chain((station_terms.len() as u32).to_le_bytes()).chain(station_terms.iter().copied())
            .fold(old,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==0||digest==old{return Err("invalid station scene authority fingerprint".into());}
        self.digest=digest;self.normal_scene=true;self.fleet_limits=None;self.fleet_wire_inputs=None;Ok(self)
    }
    /// Explicit separately selected local Solo original Jetpack capability,
    /// applied AFTER actual normal/Station terms, BEFORE any compact storage
    /// selection. The caller supplies the actual independently validated
    /// immutable eight-term profile bytes, never runtime reserve or price.
    pub(crate) fn with_jetpack_solo_terms(mut self,terms:&[u8])->Result<Self,String>{
        if self.jetpack_solo||self.compact_solo_storage||self.compact_network_storage||!self.world_time
            ||terms.is_empty()||terms.len()>256{return Err("invalid explicit Solo jetpack identity".into());}
        let old=self.digest;
        let digest=b"ExplicitForestJetpackSoloV1\0".iter().copied()
            .chain((terms.len() as u32).to_le_bytes()).chain(terms.iter().copied())
            .fold(old,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==old||digest==0{return Err("invalid selected Solo jetpack fingerprint".into());}
        self.digest=digest;self.jetpack_solo=true;
        // Fleet's actual local typed terms are already part of old digest;
        // explicitly local selected pack never publishes a V6 wire table.
        self.fleet_limits=None;self.fleet_wire_inputs=None;Ok(self)
    }
    pub(crate) fn jetpack_solo_enabled(&self)->bool{self.jetpack_solo}
    /// Explicit local compact storage over the exact already validated
    /// V3/V4/V5 immutable identity, including normal HD/station terms.
    /// No legacy bytes change and no network lane receives this profile.
    pub(crate) fn with_compact_solo_storage(mut self)->Result<Self,String>{
        if self.compact_solo_storage||self.compact_network_storage{return Err("compact extended storage already selected".into());}
        let old=self.digest;
        let digest=b"ExplicitCompactExtendedSoloStorageV1\0".iter().copied()
            .chain(self.compact_snapshot_version.to_le_bytes())
            .fold(old,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==old||digest==0{return Err("invalid compact extended identity".into());}
        self.digest=digest;self.compact_solo_storage=true;
        self.fleet_limits=None;self.fleet_wire_inputs=None; // local Fleet uses its actual frozen profile, not a wire table
        Ok(self)
    }
    /// Separate explicit non-HD compact Host/Guest storage identity over the
    /// exact already validated Extended terms. Network V12 and the on-disk
    /// compact snapshot version are frozen in a distinct salt. V6, if present,
    /// gets revalidated using the *original* immutable physical/economy terms
    /// and newly computed digest, never the old profile or a permissive table.
    pub(crate) fn with_compact_network_storage(mut self)->Result<Self,String>{
        if self.compact_solo_storage||self.compact_network_storage||self.normal_scene||self.jetpack_solo
            ||self.fleet_limits.is_some()!=self.fleet_wire_inputs.is_some(){
            return Err("invalid explicit compact extended network selection".into());
        }
        let old=self.digest;
        let digest=b"ExplicitCompactExtendedNetworkStorageV1\0".iter().copied()
            .chain(self.compact_snapshot_version.to_le_bytes())
            .chain(crate::transport::COMPACT_FROST_WIRE_VERSION.to_le_bytes())
            .fold(old,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==old||digest==0{return Err("invalid compact extended network identity".into());}
        let rebound=self.fleet_wire_inputs.as_ref().map(|inputs|inputs.rebound(digest)).transpose()?;
        self.digest=digest;self.compact_network_storage=true;self.fleet_limits=rebound;Ok(self)
    }
    /// Mandatory physical V15 topology is a DISTINCT independently selected
    /// compact network profile. Old V12/V14 peers cannot share the same
    /// JoinTicket/profile and silently skip the structural barrier. The
    /// actual frozen industry terms were already hashed above; no dynamic
    /// topology/peer state, purchased rows or duplicate pricing enters it.
    pub(crate) fn with_industry_topology_v15(mut self)->Result<Self,String>{
        if self.industry_topology_v15||self.hd_network_scene.is_some()||!self.compact_network_storage||self.compact_solo_storage||self.normal_scene||self.jetpack_solo
            ||!self.industry||!self.world_time||self.fleet_limits.is_some()!=self.fleet_wire_inputs.is_some(){
            return Err("invalid mandatory V15 compact industry topology selection".into());
        }
        let old=self.digest;
        let digest=b"ExplicitCompactExtendedMandatoryIndustryTopologyV15\0".iter().copied()
            .chain(crate::transport::INDUSTRY_TOPOLOGY_WIRE_VERSION.to_le_bytes())
            .fold(old,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==old||digest==0{return Err("invalid mandatory V15 compact industry fingerprint".into());}
        let rebound=self.fleet_wire_inputs.as_ref().map(|inputs|inputs.rebound(digest)).transpose()?;
        self.digest=digest;self.industry_topology_v15=true;self.fleet_limits=rebound;Ok(self)
    }
    /// Distinct selected HD *scene profile*, using the existing canonical
    /// compact V12 Frost transport. Typed owner constructs this only from
    /// FrozenNormalSceneTerms verified against the actual placement/bank.
    /// No V16 packet protocol or mutable authority is implied.
    pub(crate) fn with_hd_network_scene_v16(mut self,scene_terms:&[u8],plan:&[u8],tree_profile:u64)->Result<Self,String>{
        if self.hd_network_scene.is_some()||self.industry_topology_v15||!self.compact_network_storage
            ||self.compact_solo_storage||self.normal_scene||self.jetpack_solo||self.industry
            ||!self.world_time||!self.research||!self.configured_heat||self.fleet_limits.is_some()||self.fleet_wire_inputs.is_some()
            ||scene_terms.is_empty()||scene_terms.len()>16*1024||plan.is_empty()||plan.len()>12*1024||tree_profile==0{
            return Err("invalid explicitly selected original HD network scene terms".into());
        }
        let old=self.digest;
        let digest=b"ExplicitCompactExtendedHdNetworkSceneV16".iter().copied()
            .chain((scene_terms.len() as u32).to_le_bytes()).chain(scene_terms.iter().copied())
            .chain((plan.len() as u32).to_le_bytes()).chain(plan.iter().copied()).chain(tree_profile.to_le_bytes())
            .fold(old,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==old||digest==0{return Err("invalid selected HD network profile fingerprint".into());}
        self.digest=digest;self.hd_network_scene=Some(HdNetworkSceneIdentity{plan:plan.to_vec(),tree_profile,combined:None});Ok(self)
    }
    pub(crate) fn hd_network_scene_selection(&self)->Option<(&[u8],u64)>{
        self.hd_network_scene.as_ref().map(|s|(s.plan.as_slice(),s.tree_profile))
    }
    /// Distinct combined original HD Host/Guest profile. This is a new
    /// immutable selection, NOT old V15 + V16 interpreted as compatible.
    /// Existing compact Frost and base V6 limits are rebound to this digest;
    /// native activation stays quarantined until combined topology and the
    /// actual researched Fleet/robot/Jetpack presentation contracts exist.
    pub(crate) fn with_hd_combined_network_v17(mut self,scene:&[u8],plan:&[u8],tree_profile:u64,station:&[u8],jetpack:&[u8])->Result<Self,String>{
        if self.hd_network_scene.is_some()||self.industry_topology_v15||!self.compact_network_storage
            ||self.compact_solo_storage||self.normal_scene||self.jetpack_solo||!self.industry
            ||!self.world_time||!self.research||!self.configured_heat||self.fleet_limits.is_none()||self.fleet_wire_inputs.is_none()
            ||scene.is_empty()||scene.len()>16*1024||plan.is_empty()||plan.len()>12*1024||tree_profile==0
            ||station.is_empty()||station.len()>128*1024||jetpack.is_empty()||jetpack.len()>256{
            return Err("invalid explicit combined original HD network terms".into());
        }
        let old=self.digest;
        let mut bytes=b"ExplicitCompactExtendedHdCombinedNetworkV17\0".to_vec();
        bytes.extend(crate::transport::INDUSTRY_TOPOLOGY_WIRE_VERSION.to_le_bytes());
        for block in [scene,plan,station,jetpack]{bytes.extend((block.len() as u32).to_le_bytes());bytes.extend(block);}
        bytes.extend(tree_profile.to_le_bytes());
        let digest=bytes.iter().copied().fold(old,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==old||digest==0{return Err("invalid combined original HD network fingerprint".into());}
        let rebound=self.fleet_wire_inputs.as_ref().map(|inputs|inputs.rebound(digest)).transpose()?;
        self.digest=digest;self.industry_topology_v15=true;self.fleet_limits=rebound;
        self.hd_network_scene=Some(HdNetworkSceneIdentity{plan:plan.to_vec(),tree_profile,
            combined:Some(HdCombinedNetworkTerms{scene:scene.to_vec(),station:station.to_vec(),jetpack:jetpack.to_vec(),generator:None,local_split:false})});
        Ok(self)
    }
    /// Generator-inclusive V19 is a distinct immutable matching-build
    /// capability. The base validated industry bytes already bind the
    /// independently pinned generator asset and robot-only power terms.
    /// Finalize a new domain over the complete combined scene identity;
    /// the intermediate V17 digest is never published as this profile.
    pub(crate) fn with_hd_combined_network_v19(self,scene:&[u8],plan:&[u8],tree_profile:u64,station:&[u8],jetpack:&[u8],generator:&[u8])->Result<Self,String>{
        if generator.is_empty()||generator.len()>256{return Err("invalid selected original generator identity terms".into());}
        let mut selected=self.with_hd_combined_network_v17(scene,plan,tree_profile,station,jetpack)?;
        let prior=selected.digest;
        let digest=b"ExplicitCompactExtendedHdCombinedGeneratorV19\0".iter().copied()
            .chain(19u32.to_le_bytes()).chain(2u16.to_le_bytes())
            .chain((generator.len() as u32).to_le_bytes()).chain(generator.iter().copied())
            .fold(prior,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==prior||digest==0{return Err("invalid selected combined generator fingerprint".into());}
        let rebound=selected.fleet_wire_inputs.as_ref().map(|inputs|inputs.rebound(digest)).transpose()?;
        selected.hd_network_scene.as_mut().and_then(|s|s.combined.as_mut())
            .ok_or("actual combined generator source missing")?.generator=Some(generator.to_vec());
        selected.digest=digest;selected.fleet_limits=rebound;Ok(selected)
    }
    /// Distinct socket-free two-local-player role over the exact generator
    /// profile. Native LAN credentials never select this identity.
    pub(crate) fn with_local_split(mut self)->Result<Self,String>{
        if self.local_split_selected()||self.hd_combined_generator_network_terms().is_none(){return Err("local split requires original selected generator profile".into());}
        let prior=self.digest;
        let digest=b"ExplicitCompactExtendedLocalSplitV1\0".iter().copied().fold(prior,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==prior||digest==0{return Err("invalid selected local split fingerprint".into());}
        self.fleet_limits=self.fleet_wire_inputs.as_ref().map(|inputs|inputs.rebound(digest)).transpose()?;
        self.hd_network_scene.as_mut().and_then(|s|s.combined.as_mut()).ok_or("actual local split original terms missing")?.local_split=true;
        self.digest=digest;Ok(self)
    }
    /// Distinct explicitly selected durable sparse ground/transfer protocol.
    /// Existing Solo/V17/V19/local split fingerprints remain byte-identical.
    pub(crate) fn with_paged_ground(mut self)->Result<Self,String>{
        if self.paged_ground||!self.requires_compact_frost||!(self.compact_solo_storage||self.compact_network_storage){return Err("paged ground requires actual selected compact authority".into());}
        let prior=self.digest;let digest=b"ExplicitPagedGroundV1+TopologyMutationV23\0".iter().copied().fold(prior,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        if digest==prior||digest==0{return Err("invalid selected paged ground fingerprint".into());}
        self.fleet_limits=self.fleet_wire_inputs.as_ref().map(|inputs|inputs.rebound(digest)).transpose()?;
        self.digest=digest;self.paged_ground=true;Ok(self)
    }
    pub(crate) fn paged_ground_selected(&self)->bool{self.paged_ground}
    fn topology_mutation_selected(&self)->bool{self.paged_ground_selected()&&!self.local_split_selected()&&self.hd_combined_generator_network_terms().is_some()}
    pub(crate) fn local_split_selected(&self)->bool{
        self.hd_network_scene.as_ref().and_then(|s|s.combined.as_ref()).is_some_and(|c|c.local_split)
    }
    pub(crate) fn hd_combined_generator_network_terms(&self)->Option<&[u8]>{
        self.hd_network_scene.as_ref()?.combined.as_ref()?.generator.as_deref()
    }
    pub(crate) fn hd_combined_network_terms(&self)->Option<(&[u8],&[u8],&[u8])>{
        let terms=self.hd_network_scene.as_ref()?.combined.as_ref()?;
        Some((terms.scene.as_slice(),terms.station.as_slice(),terms.jetpack.as_slice()))
    }
    fn valid_hd_network_scene(&self)->bool{
        self.hd_network_scene.as_ref().is_none_or(|s|{
            if !self.compact_network_storage||self.compact_solo_storage||self.normal_scene||self.jetpack_solo
                ||!self.world_time||!self.research||!self.configured_heat||s.plan.is_empty()||s.plan.len()>12*1024||s.tree_profile==0{return false;}
            match s.combined.as_ref(){
                None=>!self.industry_topology_v15&&!self.industry&&self.fleet_limits.is_none()&&self.fleet_wire_inputs.is_none(),
                Some(c)=>self.industry_topology_v15&&self.industry&&self.fleet_limits.is_some()&&self.fleet_wire_inputs.is_some()
                    &&!c.scene.is_empty()&&c.scene.len()<=16*1024&&!c.station.is_empty()&&c.station.len()<=128*1024
                    &&!c.jetpack.is_empty()&&c.jetpack.len()<=256
                    &&c.generator.as_ref().is_none_or(|g|!g.is_empty()&&g.len()<=256)&&(!c.local_split||c.generator.is_some()),
            }
        })
    }
    pub(crate) fn industry_topology_v15(&self)->bool{self.industry_topology_v15}
    pub(crate) fn compact_network_storage(&self)->bool{self.compact_network_storage}
    pub(crate) fn compact_solo_storage(&self)->bool{self.compact_solo_storage}
    pub(crate) fn fingerprint(&self)->u64 { self.digest }
    pub(crate) fn world_time_enabled(&self)->bool { self.world_time }
    pub(crate) fn configured_heat_enabled(&self)->bool {self.configured_heat}
    pub(crate) fn research_enabled(&self)->bool {self.research}
    pub(crate) fn validate_base(&self,profile:&GlobalSaveProfile,economy:&ForestEconomy,settings:&StorySettings)->Result<(),String> {
        if economy.sandbox() || self.configured_heat!=economy.configured_heat_enabled()
            || (!self.research&&economy.research_heat_factors()!=ResearchHeatFactors::default())
            || self.compact_snapshot_version!=profile.compact_snapshot_version()
            || self.requires_compact_frost!=profile.requires_compact_frost()
            || self.base!=global_checkpoint_network_profile(profile,economy,settings)? {
            Err("extended authority base profile mismatch".into())
        } else {Ok(())}
    }
}

/// Callers create this from the same authoritative global save profile and
/// tracked balancing on both peers. A guest may load a fresh economy only to
/// obtain the immutable config fingerprint; this adapter never owns or mutates
/// a guest wallet. Ownership/spending/selected tool and area are NOT profile
/// inputs because they evolve inside one world/session.
#[derive(Clone, Debug, PartialEq)]
pub struct GlobalCoopWorld {
    network: WorldIdentity,
    save_world: ForestWorldIdentity,
    face_resolution: u32,
    selected_recipe: Option<crate::terrain::SelectedPlanetRecipe>,
    story_settings: Option<StorySettings>,
    extended: Option<ExtendedProfileIdentity>,
    // Explicit independent compact Normal tool-only network selection.
    compact_frost:bool,
}
impl GlobalCoopWorld {
    pub fn fresh(profile: &GlobalSaveProfile, economy: &ForestEconomy) -> Result<Self, String> {
        let network = fresh_world(profile_id(profile, economy)?)?;
        Self::for_network(profile, economy, network)
    }
    /// Both reconnecting peers use the exact persisted epoch and profile, or
    /// fail before spawning sockets. An unknown guest starts from a verified
    /// private JoinTicket's network world, not a guessed seed or address.
    pub fn for_network(
        profile: &GlobalSaveProfile,
        economy: &ForestEconomy,
        network: WorldIdentity,
    ) -> Result<Self, String> {
        if profile.requires_compact_frost() || network.epoch == 0 || network.profile != profile_id(profile, economy)? {
            return Err(
                "global coop epoch/profile does not match frozen world and balancing".into(),
            );
        }
        Ok(Self {
            network,
            save_world: profile.identity().clone(),
            face_resolution: profile.face_resolution(),
            selected_recipe: profile.selected_size().map(|size| size.terrain_recipe()),
            story_settings: None,
            extended: None,
            compact_frost:false,
        })
    }
    /// New checkpoint-compatible globe; legacy isolated preview epochs remain separate.
    pub fn fresh_with_story(
        profile: &GlobalSaveProfile,
        economy: &ForestEconomy,
        settings: &StorySettings,
    ) -> Result<Self, String> {
        let network = fresh_world(global_checkpoint_network_profile(
            profile, economy, settings,
        )?)?;
        Self::for_network_with_story(profile, economy, settings, network)
    }
    pub fn for_network_with_story(
        profile: &GlobalSaveProfile,
        economy: &ForestEconomy,
        settings: &StorySettings,
        network: WorldIdentity,
    ) -> Result<Self, String> {
        if profile.requires_compact_frost() || network.epoch == 0
            || network.profile != global_checkpoint_network_profile(profile, economy, settings)?
        {
            return Err("checkpoint globe coop profile mismatch".into());
        }
        Ok(Self {
            network,
            save_world: profile.identity().clone(),
            face_resolution: profile.face_resolution(),
            selected_recipe: profile.selected_size().map(|size| size.terrain_recipe()),
            story_settings: Some(settings.clone()),
            extended: None,
            compact_frost:false,
        })
    }
    pub(crate) fn for_extended_network(
        profile:&GlobalSaveProfile,economy:&ForestEconomy,settings:&StorySettings,
        network:WorldIdentity,identity:ExtendedProfileIdentity,
    )->Result<Self,String> {
        identity.validate_base(profile,economy,settings)?;
        if !identity.valid_hd_network_scene()||identity.compact_solo_storage||identity.normal_scene||identity.jetpack_solo||network.epoch==0 || network.profile!=identity.fingerprint() {
            return Err("foreign or Solo-only extended globe coop world".into());
        }
        let compact_frost=identity.compact_network_storage();
        if profile.requires_compact_frost() && !compact_frost {
            return Err("selected Planetengröße requires an explicit compact network identity".into());
        }
        if identity.fleet_limits.as_ref().is_some_and(|limits|limits.profile_id()!=network.profile){
            return Err("foreign extended fleet limit digest".into());
        }
        Ok(Self{network,save_world:profile.identity().clone(),face_resolution:profile.face_resolution(),selected_recipe:profile.selected_size().map(|size|size.terrain_recipe()),story_settings:Some(settings.clone()),extended:Some(identity),compact_frost})
    }
    fn compact_profile(profile:&GlobalSaveProfile,economy:&ForestEconomy,settings:&StorySettings)->Result<u64,String>{
        if economy.sandbox()||economy.configured_heat_enabled()||settings.planet_completion_reward!=0
            ||settings.village_milestones.iter().any(|m|m.reward!=0){
            return Err("compact network requires explicit Normal direct tool-only/no-reward story profile".into());
        }
        crate::global_checkpoint::compact_checkpoint_profile_for_frost(global_checkpoint_network_profile(profile,economy,settings)?,profile.compact_snapshot_version())
    }
    pub(crate) fn fresh_compact_with_story(profile:&GlobalSaveProfile,economy:&ForestEconomy,settings:&StorySettings)->Result<Self,String>{
        let network=fresh_world(Self::compact_profile(profile,economy,settings)?)?;
        Self::for_compact_network_with_story(profile,economy,settings,network)
    }
    pub(crate) fn for_compact_network_with_story(profile:&GlobalSaveProfile,economy:&ForestEconomy,settings:&StorySettings,
        network:WorldIdentity)->Result<Self,String>{
        if network.epoch==0||network.profile!=Self::compact_profile(profile,economy,settings)?{
            return Err("foreign explicit compact network profile/epoch".into());
        }
        Ok(Self{network,save_world:profile.identity().clone(),face_resolution:profile.face_resolution(),selected_recipe:profile.selected_size().map(|size|size.terrain_recipe()),story_settings:Some(settings.clone()),extended:None,compact_frost:true})
    }
    pub(crate) fn compact_frost_enabled(&self)->bool{self.compact_frost}
    fn fleet_limits(&self)->Option<&FleetWireLimits>{self.extended.as_ref()?.fleet_limits.as_ref()}
    pub fn network(&self) -> WorldIdentity {
        self.network
    }
    pub fn save_world(&self) -> &ForestWorldIdentity {
        &self.save_world
    }
    pub fn face_resolution(&self) -> u32 { self.face_resolution }
    pub fn snow_depth_m(&self) -> f64 {
        self.save_world.nominal_frost_thickness_m
    }
    fn terrain_ok(&self, terrain: &ForestTerrain) -> bool {
        terrain.seed() == self.save_world.seed
            && terrain.radius_m().to_bits() == self.save_world.radius_m.to_bits()
            && FrozenTerrainSettings::from(terrain.settings()) == self.save_world.terrain
            && terrain.selected_planet_recipe() == self.selected_recipe
    }
    fn surface_ok(&self, frost: &FrostSurface) -> bool {
        frost.radius_m().to_bits() == self.save_world.radius_m.to_bits()
            && frost.face_resolution() == self.face_resolution
            && frost.is_compact()==self.compact_frost
    }
    fn profile_ok(
        &self,
        profile: &GlobalSaveProfile,
        economy: &ForestEconomy,
    ) -> Result<(), String> {
        if profile.face_resolution()!=self.face_resolution
            || profile.selected_size().map(|size|size.terrain_recipe())!=self.selected_recipe
            || (profile.requires_compact_frost() && !self.compact_frost) {
            return Err("foreign global coop Frost raster/storage".into());
        }
        if let Some(identity)=&self.extended {
            let settings=self.story_settings.as_ref().ok_or("extended globe missing story settings")?;
            if profile.identity()!=&self.save_world || self.network.profile!=identity.fingerprint()
                ||!identity.valid_hd_network_scene()||identity.compact_network_storage()!=self.compact_frost||identity.compact_solo_storage||identity.normal_scene||identity.jetpack_solo
                ||identity.fleet_limits.as_ref().is_some_and(|limits|limits.profile_id()!=self.network.profile) {
                return Err("foreign extended coop authority".into());
            }
            return identity.validate_base(profile,economy,settings);
        }
        if profile.identity() != &self.save_world
            || match &self.story_settings {
                Some(settings) if self.compact_frost=>Self::compact_profile(profile,economy,settings)?,
                Some(settings) => global_checkpoint_network_profile(profile, economy, settings)?,
                None => profile_id(profile, economy)?,
            } != self.network.profile
        {
            return Err("global coop save/authority profile mismatch".into());
        }
        Ok(())
    }
}

/// Lossless typed row conversion. Kept in this globe adapter (not legacy
/// transport), because older transport-only examples deliberately do not load
/// the world/mark renderer. GuestObjectReplica still validates actual IDs.
pub fn object_mark_to_wire(mark: &ObjectMarkEntry) -> Result<ObjectWireMark, String> {
    let id = match mark.id {
        DecorId::Vegetation(id) => ObjectWireId::Vegetation(id.0),
        DecorId::Building(id) => ObjectWireId::Building {
            seed: id.seed,
            village: id.village.0,
            slot: id.slot,
        },
        DecorId::Road(_) => return Err("road cannot carry object coating mark".into()),
    };
    Ok(ObjectWireMark {
        id,
        point_m: mark.point_m.to_array(),
        radius_m: mark.radius_m,
    })
}
pub fn object_mark_from_wire(mark: ObjectWireMark) -> ObjectMarkEntry {
    let id = match mark.id {
        ObjectWireId::Vegetation(id) => DecorId::Vegetation(VegetationId(id)),
        ObjectWireId::Building {
            seed,
            village,
            slot,
        } => DecorId::Building(PlacementId {
            seed,
            village: VillageId(village),
            slot,
        }),
    };
    ObjectMarkEntry {
        id,
        point_m: Vec3::from_array(mark.point_m),
        radius_m: mark.radius_m,
    }
}
pub fn object_snapshot_to_wire(
    snapshot: &ObjectMarkSnapshot,
) -> Result<ObjectWireSnapshot, String> {
    if snapshot.entries.len() > MAX_OBJECT_WIRE_MARKS {
        return Err("object snapshot wire cap".into());
    }
    Ok(ObjectWireSnapshot {
        revision: snapshot.revision,
        entries: snapshot
            .entries
            .iter()
            .map(object_mark_to_wire)
            .collect::<Result<_, _>>()?,
    })
}
pub fn object_snapshot_from_wire(snapshot: ObjectWireSnapshot) -> ObjectMarkSnapshot {
    ObjectMarkSnapshot {
        revision: snapshot.revision,
        entries: snapshot
            .entries
            .into_iter()
            .map(object_mark_from_wire)
            .collect(),
    }
}
/// Adapt the sparse rows from ObjectReplicaDelta::between. Caller provides
/// canonical mark rows and insertion ordinals, not heat/contact commands.
pub fn object_delta_to_wire(
    base_revision: u64,
    revision: u64,
    edits: impl IntoIterator<Item = (u16, ObjectMarkEntry)>,
) -> Result<ObjectWireDelta, String> {
    let mut rows = Vec::new();
    for (index, mark) in edits {
        if rows.len() >= MAX_OBJECT_WIRE_EDITS {
            return Err("object delta wire cap".into());
        }
        rows.push(ObjectWireEdit {
            index,
            mark: object_mark_to_wire(&mark)?,
        });
    }
    Ok(ObjectWireDelta {
        base_revision,
        revision,
        edits: rows,
    })
}
/// Convert actual host-side movement to a presentation-only wire body.
pub fn body_pose_from_movement(movement: &GlobalMovement, settings: &MovementSettings) -> BodyPose {
    let camera = movement.camera_pose(settings);
    body_pose(
        movement.foot_body(),
        movement.heading(),
        camera,
        movement.grounded(),
        movement.crouched(),
    )
}
pub fn body_pose_from_peer(peer: &PeerPoseSnapshot) -> BodyPose {
    body_pose(
        peer.foot_body,
        peer.heading,
        peer.camera,
        peer.grounded,
        peer.crouched,
    )
}
fn body_pose(
    foot: DVec3,
    heading: DVec3,
    camera: CameraPose,
    grounded: bool,
    crouched: bool,
) -> BodyPose {
    BodyPose {
        foot_body: foot.to_array(),
        heading: heading.to_array(),
        camera_origin: camera.origin_body.to_array(),
        camera_forward: camera.forward.to_array(),
        camera_up: camera.up.to_array(),
        camera_right: camera.right.to_array(),
        grounded,
        crouched,
    }
}
pub fn body_pose_camera(pose: &BodyPose) -> CameraPose {
    CameraPose {
        origin_body: DVec3::from_array(pose.camera_origin),
        forward: DVec3::from_array(pose.camera_forward),
        up: DVec3::from_array(pose.camera_up),
        right: DVec3::from_array(pose.camera_right),
    }
}
fn body_pose_world_ok(world: &GlobalCoopWorld, pose: &BodyPose) -> bool {
    let radius = world.save_world.radius_m;
    let foot = DVec3::from_array(pose.foot_body).length();
    foot.is_finite() && (radius * 0.5..=radius * 1.5).contains(&foot)
}
/// TRUSTED host-only camera sample from body-space movement and the game's
/// actual solid first-hit scene query. `None` blocker means the trusted local
/// scene found none; invalid blockers fail closed in first_ground_contact.
/// Do not derive from the guest heat packet. The caller must pass None while
/// guest input authority, focus/scene or movement state is missing/invalid.
#[derive(Clone, Copy, Debug)]
pub struct HostView {
    pub camera: CameraPose,
    pub scene_blocker_m: Option<f64>,
    pub controls_enabled: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct TrustedGuestView {
    pub view: HostView,
    /// Host-authorized equipment index in the shared owned tool catalog.
    /// The current guest wire request does not contain a tool index.
    pub tool_index: usize,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct HostFrameInput {
    pub host: Option<HostView>,
    pub guest: Option<TrustedGuestView>,
    /// Actual host held input, not a second heat timer. PreviewCoopHost owns
    /// cooldown/receipt gating and is called once per bounded simulated frame.
    pub host_heat_held: bool,
}
/// Actual host-owned current camera and stance. Scene blocker in the existing
/// view is not sufficient for this path: the caller's resolver must scan the
/// true full scene and supply its first actual Ground/Object target.
#[derive(Clone, Copy, Debug)]
pub struct RoutedHostView {
    pub view: HostView,
    pub eye_height_m: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct RoutedGuestView {
    pub binding: SessionBinding,
    pub view: RoutedHostView,
    pub tool_index: usize,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct RoutedHostFrameInput {
    pub host: Option<RoutedHostView>,
    pub guest: Option<RoutedGuestView>,
    pub host_heat_held: bool,
}
#[derive(Clone, Copy, Debug)]
pub struct HostRouteQuery {
    pub binding: SessionBinding,
    pub view: RoutedHostView,
    pub tool_index: usize,
    /// Exact profile witnessed by the actual Host wallet; never guest-supplied.
    pub effective_pulse:Option<HeatPulse>,
    /// Trusted close-gesture identity from the same authoritative catalog.
    pub close_gesture_id:Option<&'static str>,
}
#[derive(Clone, Copy, Debug)]
pub enum RoutedHeatContact {
    Ground(GroundContact),
    Object(ObjectFrostContact),
    /// Real local scene read with no eligible snow contact; never an aim or
    /// surface. Only the explicit configured activation route may consume it.
    ConfiguredNoContact,
    /// Real direct guest scene query found no eligible snow. Only explicitly
    /// negotiated V8 may consume this; legacy resolver still rejects it.
    GuestDirectNoContact(DirectNoContact),
}
/// Session owner's actual scene/mark bridge. The host calculates query camera
/// and equipment from trusted simulation; NO client direction is supplied to
/// `resolve`. `commit_object` is called exactly once only for a newly accepted
/// zero-ground-area pulse. Recheck real object geometry on that current ray;
/// the immutable frost and canonical consumed pulse are the only data granted.
/// Accepted fictional game-effect visual lifecycle. These fields contain no
/// budget, area grant, mutable scene authority or second timing source.
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct ConfiguredVisualAction {
    pub actor:u64,pub mount_generation:u64,pub serial:u64,pub tool_index:usize,
    pub origin_body:DVec3,pub end_body:DVec3,pub launched_owner_s:f64,pub due_owner_s:f64,
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum ConfiguredVisualStage {
    Started,
    Ground{point_body:DVec3,normal_body:Option<DVec3>,changed:bool},
    Object{point_body:DVec3,normal_body:Option<DVec3>,changed:bool},
    NoContact, Cancelled,
}
#[derive(Clone,Copy,Debug,PartialEq)]
pub enum ConfiguredVisualEvent {
    Path{action:ConfiguredVisualAction,stage:ConfiguredVisualStage,observed_owner_s:f64},
    /// A locally accepted cadence event with no eligible snow contact.
    /// There is deliberately no position, arrival, surface or queued action.
    ActivationOnly{actor:u64,mount_generation:u64,serial:u64,tool_index:usize,observed_owner_s:f64},
}
impl ConfiguredVisualEvent {
    pub fn actor(self)->u64{match self{Self::Path{action,..}=>action.actor,Self::ActivationOnly{actor,..}=>actor}}
}
#[derive(Default,Debug)]
pub struct ConfiguredVisualBatch {
    pub world:Option<WorldIdentity>,pub owner_now_s:Option<f64>,pub reset:bool,
    pub events:Vec<ConfiguredVisualEvent>,
    /// Existing accepted Guest lifecycles, observed locally by the actual
    /// Host. Exactly the same typed metadata used for the optional V10
    /// reply, not a received/replayed packet or a second queue/clock.
    pub(crate) guest_events:Vec<(SessionBinding,ConfiguredLifecycle)>,
}

pub enum HostConfiguredCompletion {
    Ground { accepted: AcceptedConfiguredPulse, contact: GroundContact, visual:ConfiguredVisualAction },
    /// Discarded or visual-only object completion. No ground credit.
    NoGround,
}
pub trait GlobalRoutedHeat {
    fn resolve(
        &mut self,
        query: HostRouteQuery,
        frost: &FrostSurface,
        tool: &ForestTool,
    ) -> Result<Option<RoutedHeatContact>, String>;
    fn current_object_revision(&self)->Option<u64>{None}
    fn commit_object(
        &mut self,
        query: HostRouteQuery,
        accepted: AcceptedObjectPulse,
        contact: ObjectFrostContact,
        frost: &FrostSurface,
    ) -> Result<bool, String>;
    fn commit_configured(
        &mut self,
        _query: HostRouteQuery,
        _accepted: AcceptedConfiguredPulse,
        _contact: RoutedHeatContact,
        _frost: &FrostSurface,
        _economy: &ForestEconomy,
        _owner_now_s:f64,
    )->Result<(),String> {
        Err("configured heat owner route not installed".into())
    }
    fn commit_configured_activation(&mut self,_query:HostRouteQuery,_accepted:AcceptedConfiguredActivation,
        _economy:&ForestEconomy,_owner_now_s:f64)->Result<(),String>{
        Err("configured no-contact owner route not installed".into())
    }
    /// Return the next owner-validated due action, after the current canonical
    /// scene has been read again. Ground completion is committed immediately
    /// before asking for the next (possibly overlapping) effect.
    fn next_configured_due(
        &mut self,
        _input: RoutedHostFrameInput,
        _frost: &FrostSurface,
        _economy: &ForestEconomy,
        _owner_now_s:f64,
    )->Result<Option<HostConfiguredCompletion>,String> { Ok(None) }
    /// Presentation callback only AFTER the actual host canonical ground
    /// result committed; no new grant or reuse of the initial scene contact.
    fn configured_ground_committed(&mut self,_visual:ConfiguredVisualAction,_contact:GroundContact,_changed:bool,_owner_now_s:f64){}
    /// Existing queue owner receives the real current source before a due
    /// scene read, then the actual canonical receipt (not a synthetic hit).
    fn current_configured_source(&mut self,_source:u64){}
    fn configured_ground_receipt(&mut self,visual:ConfiguredVisualAction,contact:GroundContact,action:&HostAction,now:f64){
        self.configured_ground_committed(visual,contact,action.credited_m2>0.,now)
    }
}
struct GlobalRouteBridge<'a> {
    world: &'a GlobalCoopWorld,
    terrain: &'a ForestTerrain,
    input: RoutedHostFrameInput,
    owner: &'a mut dyn GlobalRoutedHeat,
    last_object: Option<(HostRouteQuery, ObjectFrostContact)>,
    last_configured: Option<(HostRouteQuery,RoutedHeatContact)>,
    last_configured_no_contact:Option<HostRouteQuery>,
    local_activation_enabled:bool,
    direct_action_selected:bool,
    last_guest_action:Option<(SessionBinding,usize,DirectActionRead)>,
    host_observer_selected:bool,
    host_tools_observer_selected:bool,
    last_host_action:Option<(SessionBinding,usize,DirectActionRead)>,
    equipment_selected:Option<(SessionBinding,GuestEquipment)>,
    equipment_configured:bool,
    guest_ground: Option<GroundContact>,
    host_ground: Option<GroundContact>,
}
impl RoutedHostHeat for GlobalRouteBridge<'_> {
    fn resolve(
        &mut self,
        binding: SessionBinding,
        frost: &FrostSurface,
        economy: &ForestEconomy,
    ) -> Result<Option<RoutedPeerAim>, String> {
        self.last_object = None;
        self.last_configured = None;
        self.last_configured_no_contact=None;self.last_guest_action=None;self.last_host_action=None;
        if !self.world.surface_ok(frost) || binding.world != self.world.network {
            return Err("foreign routed heat world".into());
        }
        let local = binding.peer == HOST_PEER;
        if local {
            self.host_ground = None;
        } else {
            self.guest_ground = None;
        }
        let query = if local {
            self.input.host.map(|view| HostRouteQuery {
                binding,
                view,
                tool_index: economy.selected_index(),effective_pulse:None,close_gesture_id:None,
            })
        } else if binding.peer == GUEST_PEER {
            self.input
                .guest
                .filter(|g| g.binding == binding)
                .map(|g| HostRouteQuery {
                    binding,
                    view: g.view,
                    tool_index: g.tool_index,effective_pulse:None,close_gesture_id:None,
                })
        } else {
            None
        };
        let Some(mut query) = query else {
            return Ok(None);
        };
        let camera = query.view.view.camera;
        if !query.view.view.controls_enabled
            || !query.view.eye_height_m.is_finite()
            || !(0.0..=3.0).contains(&query.view.eye_height_m)
            || !camera.origin_body.is_finite()
            || camera.origin_body.length_squared() == 0.
            || !camera.forward.is_finite()
            || (camera.forward.length_squared() - 1.).abs() > 1e-6
        {
            return Ok(None);
        }
        let Some(tool)=economy.tools().get(query.tool_index) else { return Ok(None); };
        let configured=matches!(&tool.effect,ForestHeatEffect::Configured(_));
        let terms=if configured { economy.server_configured_profile(query.tool_index) }
            else { economy.server_pulse_profile(query.tool_index) };
        let Some((pulse,_))=terms else { return Ok(None); };
        query.effective_pulse=Some(pulse);
        query.close_gesture_id=match tool.id.as_str(){"atem"=>Some("atem"),"feuerstock"=>Some("feuerstock"),_=>None};
        let Some(contact) = self.owner.resolve(query, frost, tool)? else {
            return Ok(None);
        };
        let base = f64::from(pulse.reach_m);
        let selected_v8=self.direct_action_selected&&query.tool_index==0&&tool.id=="atem";
        let selected=self.equipment_selected.is_some_and(|(b,e)|b==binding&&usize::from(e.index)==query.tool_index);
        let selected_v9=selected&&query.tool_index<DIRECT_COUNT&&tool.id==EQUIPMENT_IDS[query.tool_index];
        let selected_v10=self.local_activation_enabled&&self.equipment_configured&&selected&&!local&&binding.peer==GUEST_PEER
            &&configured&&query.tool_index>=DIRECT_COUNT&&EQUIPMENT_IDS.get(query.tool_index).is_some_and(|id|tool.id==*id);
        let guest_action=self.local_activation_enabled&&!local&&binding.peer==GUEST_PEER&&!configured&&(selected_v8||selected_v9);
        // Observe only the actual selected local Host Hauch on a positive
        // current owner frame with the separate V11 subscriber. This is not
        // a guest request, grant, local dry activation or configured lifecycle.
        let host_action=self.local_activation_enabled&&local&&binding.peer==HOST_PEER&&!configured
            &&((self.host_observer_selected&&query.tool_index==0&&tool.id=="atem")
                ||(self.host_tools_observer_selected&&(1..DIRECT_COUNT).contains(&query.tool_index)
                    &&EQUIPMENT_IDS.get(query.tool_index).is_some_and(|id|tool.id==*id)));
        let ray=ActionRay{eye_body:camera.origin_body.to_array(),forward_body:camera.forward.to_array()};
        let (point, reported, kind, reach) = match contact {
            RoutedHeatContact::GuestDirectNoContact(kind)=>{
                if guest_action{self.last_guest_action=Some((binding,query.tool_index,DirectActionRead{ray,contact:ActionContact::NoContact(kind)}));}
                return Ok(None); // the legacy grant never sees this as an aim
            }
            RoutedHeatContact::ConfiguredNoContact=>{
                if (local&&configured&&self.local_activation_enabled)||selected_v10{self.last_configured_no_contact=Some(query);}
                return Ok(None); // no point, aim or heat grant for this result
            }
            RoutedHeatContact::Ground(g) => {
                let reach = standing_ground_reach(
                    &tool.id,
                    base,
                    query.view.eye_height_m,
                    camera.origin_body,
                    camera.forward,
                );
                // Confirm exact canonical ground surface independently of
                // caller's object/solid scene query. Never accept exposed earth.
                let Some(actual) = first_ground_contact_checked(
                    self.terrain,
                    frost,
                    self.world.snow_depth_m(),
                    camera.origin_body,
                    camera.forward,
                    reach,
                    None,
                )? else {
                    return Ok(None);
                };
                if actual.point.distance(g.point) > 0.001
                    || actual.direction.distance(g.direction) * self.terrain.radius_m() > 0.001
                    || !frost.cap_has_thawable(actual.direction,f64::from(pulse.radius_m))?
                {
                    return Ok(None);
                }
                (
                    actual.point,
                    actual.distance_m,
                    HeatRouteKind::Ground,
                    reach,
                )
            }
            RoutedHeatContact::Object(o) => {
                if o.site.id != o.geometry.id
                    || o.site.surface != o.geometry.surface
                    || !matches!(
                        o.site.surface,
                        ObjectSurface::BuildingShell | ObjectSurface::VegetationSnow
                    )
                {
                    return Ok(None);
                }
                let Some(reach)=crate::global_heat::object_reach_for_contact(
                    &tool.id,query.view.eye_height_m,camera.origin_body,camera.forward,o.live_body_point,base)
                    else{return Ok(None)};
                (o.live_body_point,f64::from(o.distance_m),HeatRouteKind::Object,reach)
            }
        };
        let offset = point - camera.origin_body;
        let dist = offset.length();
        if !point.is_finite()
            || !dist.is_finite()
            || dist <= 0.
            || !reported.is_finite()
            || (reported - dist).abs() > 0.005
            || dist > reach + 1e-7
            || offset.normalize().dot(camera.forward) < 1. - 1e-6
        {
            return Ok(None);
        }
        let Some(direction) = point.try_normalize() else {
            return Ok(None);
        };
        if guest_action||host_action{
            let witness=match contact{
                RoutedHeatContact::Ground(g)=>self.terrain.sample(g.direction).map(|t|ActionContact::Ground{
                    point_body:point.to_array(),normal_body:t.normal.to_array(),changed:false}),
                RoutedHeatContact::Object(o)=>self.owner.current_object_revision().map(|revision|ActionContact::Object{
                    point_body:point.to_array(),normal_body:o.body_normal.to_array(),changed:false,revision}),
                _=>None,
            };
            if let Some(contact)=witness{
                let read=(binding,query.tool_index,DirectActionRead{ray,contact});
                if host_action{self.last_host_action=Some(read);}else{self.last_guest_action=Some(read);}
            }
        }
        if configured {
            self.last_configured=Some((query,contact));
        } else { match contact {
            RoutedHeatContact::Ground(g) => {
                if local {
                    self.host_ground = Some(g);
                } else {
                    self.guest_ground = Some(g);
                }
            }
            RoutedHeatContact::Object(o) => self.last_object = Some((query, o)),
            RoutedHeatContact::ConfiguredNoContact|RoutedHeatContact::GuestDirectNoContact(_)=>return Ok(None),
        }}
        let kind=if configured{HeatRouteKind::Configured}else{kind};
        Ok(Some(RoutedPeerAim {
            aim: PeerAim {
                eye_m: camera.origin_body,
                contact_m: point,
                ground_direction: direction,
                visible_ground: kind == HeatRouteKind::Ground,
                tool_index: query.tool_index,
            },
            kind,
            permitted_reach_m: reach,
        }))
    }
    fn commit_object(
        &mut self,
        accepted: AcceptedObjectPulse,
        frost: &FrostSurface,
    ) -> Result<bool, String> {
        let (query, contact) = self
            .last_object
            .take()
            .ok_or("accepted object pulse without actual routed scene contact")?;
        if query.binding != accepted.binding()
            || query.tool_index != accepted.aim().tool_index
            || contact.live_body_point.distance(accepted.aim().contact_m) > 1e-6
        {
            return Err("stale/mismatched accepted object pulse witness".into());
        }
        self.owner.commit_object(query, accepted, contact, frost)
    }
    fn local_direct_action(&self,binding:SessionBinding,index:usize)->Option<DirectActionRead>{
        if !self.local_activation_enabled||binding.peer!=HOST_PEER
            ||!((index==0&&self.host_observer_selected)||((1..DIRECT_COUNT).contains(&index)&&self.host_tools_observer_selected)){return None;}
        self.last_host_action.filter(|(b,i,_)|*b==binding&&*i==index).map(|(_,_,read)|read)
    }
    fn guest_direct_action(&self,binding:SessionBinding)->Option<DirectActionRead>{
        self.direct_action_selected.then_some(())?;
        self.last_guest_action.filter(|(b,i,_)|*b==binding&&*i==0).map(|(_,_,read)|read)
    }
    fn guest_equipment_action(&self,binding:SessionBinding,index:usize)->Option<DirectActionRead>{
        self.equipment_selected.filter(|(b,e)|*b==binding&&usize::from(e.index)==index)?;
        self.last_guest_action.filter(|(b,i,_)|*b==binding&&*i==index).map(|(_,_,read)|read)
    }
    fn guest_configured_action(&self,binding:SessionBinding,equipped:GuestEquipment)->Option<ConfiguredGuestRead>{
        if !self.local_activation_enabled||!self.equipment_configured||binding.peer!=GUEST_PEER
            ||self.equipment_selected!=Some((binding,equipped))||usize::from(equipped.index)<DIRECT_COUNT{return None;}
        let matches=|q:&HostRouteQuery|q.binding==binding&&q.tool_index==usize::from(equipped.index);
        if self.last_configured.as_ref().is_some_and(|(q,_)|matches(q)){Some(ConfiguredGuestRead::Contact)}
        else if self.last_configured_no_contact.as_ref().is_some_and(matches){Some(ConfiguredGuestRead::NoContact)}else{None}
    }
    fn guest_action_object_revision(&self)->Option<u64>{self.owner.current_object_revision()}
    fn local_configured_no_contact(&self,binding:SessionBinding)->Option<usize>{
        self.last_configured_no_contact.filter(|q|q.binding==binding&&binding.peer==HOST_PEER)
            .map(|q|q.tool_index)
    }
    fn commit_configured_activation(&mut self,accepted:AcceptedConfiguredActivation,
        economy:&ForestEconomy,now:f64)->Result<(),String>{
        let query=self.last_configured_no_contact.take().ok_or("accepted activation without real no-contact scene read")?;
        let guest=accepted.guest_equipment().is_some_and(|e|self.equipment_configured&&self.local_activation_enabled
            &&query.binding.peer==GUEST_PEER&&self.equipment_selected==Some((query.binding,e))&&usize::from(e.index)==query.tool_index);
        if query.binding!=accepted.binding()||(query.binding.peer!=HOST_PEER&&!guest)||query.tool_index!=accepted.tool_index(){
            return Err("stale configured no-contact witness".into());
        }
        self.owner.commit_configured_activation(query,accepted,economy,now)
    }
    fn commit_configured(
        &mut self,
        accepted: AcceptedConfiguredPulse,
        frost: &FrostSurface,
        economy: &ForestEconomy,
        owner_now_s:f64,
    )->Result<(),String> {
        let (query,contact)=self.last_configured.take()
            .ok_or("accepted configured action without actual routed scene witness")?;
        let point=match contact {
            RoutedHeatContact::Ground(g)=>g.point,
            RoutedHeatContact::Object(o)=>o.live_body_point,
            RoutedHeatContact::ConfiguredNoContact|RoutedHeatContact::GuestDirectNoContact(_)=>return Err("no-contact activation has no path witness".into()),
        };
        if query.binding!=accepted.binding() || query.tool_index!=accepted.aim().tool_index
            || accepted.guest_equipment().is_some_and(|e|!self.equipment_configured||!self.local_activation_enabled
                ||self.equipment_selected!=Some((query.binding,e))||usize::from(e.index)!=query.tool_index)
            || point.distance(accepted.aim().contact_m)>0.001 {
            return Err("stale configured action witness".into());
        }
        self.owner.commit_configured(query,accepted,contact,frost,economy,owner_now_s)
    }
}
fn resolve_contact(
    world: &GlobalCoopWorld,
    terrain: &ForestTerrain,
    frost: &FrostSurface,
    view: HostView,
    reach_m: f64,
) -> Option<GroundContact> {
    if !view.controls_enabled || !world.terrain_ok(terrain) || !world.surface_ok(frost) {
        return None;
    }
    first_ground_contact(
        terrain,
        frost,
        world.snow_depth_m(),
        view.camera.origin_body,
        view.camera.forward,
        reach_m,
        view.scene_blocker_m,
    )
}
fn trusted_aim(
    world: &GlobalCoopWorld,
    terrain: &ForestTerrain,
    frost: &FrostSurface,
    economy: &ForestEconomy,
    view: HostView,
    tool_index: usize,
) -> Option<(PeerAim, GroundContact)> {
    let (pulse, _) = economy.server_pulse_profile(tool_index)?;
    let hit = resolve_contact(world, terrain, frost, view, f64::from(pulse.reach_m))?;
    Some((
        PeerAim {
            eye_m: view.camera.origin_body,
            contact_m: hit.point,
            ground_direction: hit.direction,
            visible_ground: true,
            tool_index,
        },
        hit,
    ))
}

/// Actual ordered authenticated network lifetime transitions. Both the
/// historical local-support path and the explicit selected peer support
/// consume this SAME HostEvent loop; there is no second input admission.
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum PeerLifecycleEvent{Connect(SessionBinding),Disconnect(SessionBinding)}
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum PeerLifecycleAdmission{Accepted,SpawnDenied}
#[derive(Debug)]
pub struct HostFrameResult {
    /// Guest events (including accepted empty/denied deltas) precede local
    /// action within this tick. Raw receipts already credited once by transport.
    pub network_events: Vec<HostEvent>,
    authenticated_binding:Option<SessionBinding>,
    pub local_action: Option<Result<HostAction, String>>,
    /// Real paid due results from earlier accepted configured actions; not
    /// another local trigger/receipt grant.
    pub configured_due_actions: Vec<HostAction>,
    pub guest_contact: Option<GroundContact>,
    pub host_contact: Option<GroundContact>,
}
impl HostFrameResult {
    /// Deliver authenticated movement and connection lifecycle in actual socket
    /// order to the existing host-owned bridge. The caller retains `binding`
    /// with that bridge, ticks it on trusted host time, then uses only its
    /// validated camera witness for the next heat frame. ACK means ingress, not
    /// pose simulation. No world/pose/dt comes from a guest.
    pub fn dispatch_movement(
        &self,
        movement: &mut GlobalPeerMovement,
        binding: &mut Option<SessionBinding>,
        terrain: &ForestTerrain,
        support: &WorldSupport,
        fallback: HostSpawn,
        mut obstacle: impl FnMut(SessionBinding, DVec3, f64) -> bool,
    ) -> Result<(), String> {
        self.dispatch_movement_lifecycle(movement,binding,|owner,event|match event{
            PeerLifecycleEvent::Connect(b)=>owner.connect(b,terrain,support,fallback,&mut obstacle)
                .map(|_|()).map_err(|e|format!("peer movement connect: {e:?}")),
            PeerLifecycleEvent::Disconnect(b)=>owner.disconnect(b)
                .map_err(|e|format!("peer movement disconnect: {e:?}")),
        })
    }
    pub(crate) fn authenticated_binding(&self)->Option<SessionBinding>{self.authenticated_binding}
    /// Exact existing ingress order and sequence handling. A selected
    /// native Host supplies checked connection/eviction against the one
    /// actual movement owner; no second socket/event processing path.
    pub(crate) fn dispatch_movement_lifecycle(&self,movement:&mut GlobalPeerMovement,
        binding:&mut Option<SessionBinding>,mut lifecycle:impl FnMut(&mut GlobalPeerMovement,PeerLifecycleEvent)->Result<(),String>)
        ->Result<(),String>{
        self.dispatch_movement_lifecycle_admitted(movement,binding,|owner,event|
            lifecycle(owner,event).map(|_|PeerLifecycleAdmission::Accepted)).map(|_|())
    }
    /// Only the selected physical peer route may classify a fully rolled-back
    /// no-spawn as ordinary. Retire that binding's remaining input in this
    /// poll, without accepting it. A newer actual connection is independent.
    pub(crate) fn dispatch_movement_lifecycle_admitted(&self,movement:&mut GlobalPeerMovement,
        binding:&mut Option<SessionBinding>,mut lifecycle:impl FnMut(&mut GlobalPeerMovement,PeerLifecycleEvent)->Result<PeerLifecycleAdmission,String>)
        ->Result<Option<SessionBinding>,String>{
        let result = (|| {
            let mut denied=None;
            for event in &self.network_events {
                match event {
                    HostEvent::Connected(b) => {
                        if let Some(old) = binding.take() {
                            if lifecycle(movement,PeerLifecycleEvent::Disconnect(old))?!=PeerLifecycleAdmission::Accepted{return Err("invalid peer disconnect admission".into());}
                        }
                        denied=None;
                        match lifecycle(movement,PeerLifecycleEvent::Connect(*b))?{
                            PeerLifecycleAdmission::Accepted=>*binding=Some(*b),
                            PeerLifecycleAdmission::SpawnDenied=>denied=Some(*b),
                        }
                    }
                    HostEvent::Movement {
                        binding: b,
                        intent: i,
                    } => {
                        if denied==Some(*b){continue;}
                        if *binding != Some(*b) {
                            return Err("movement event without matching authenticated connection".into());
                        }
                        movement.submit(*b,PeerMovementIntent{sequence:i.sequence,movement:MovementInput{
                            forward:i.forward,right:i.right,sprint:i.sprint,crouch:i.crouch,jump_pressed:i.jump_pressed,
                            yaw_rad:i.yaw_rad,pitch_rad:i.pitch_rad,
                        }}).map_err(|e|format!("peer movement submit: {e:?}"))?;
                    }
                    HostEvent::Disconnected(_) | HostEvent::Error(_) => {
                        if let Some(old) = binding.take() {
                            if lifecycle(movement,PeerLifecycleEvent::Disconnect(old))?!=PeerLifecycleAdmission::Accepted{return Err("invalid peer disconnect admission".into());}
                        }
                        denied=None;
                    }
                    _ => {}
                }
            }
            Ok(denied)
        })();
        if result.is_err() {
            if let Some(old) = binding.take() {
                let _ = lifecycle(movement,PeerLifecycleEvent::Disconnect(old));
            }
        }
        result
    }
    /// Update the returned current-binding read only after the actual socket
    /// has been closed. Historical events/receipts are not fabricated/erased.
    pub(crate) fn note_closed_unadmitted_spawn(&mut self,binding:SessionBinding)->Result<(),String>{
        if self.authenticated_binding!=Some(binding){return Err("foreign denied spawn event frontier".into());}
        self.authenticated_binding=None;Ok(())
    }
    /// Ordered actual new authority deltas for render dirtiness and confirmed
    /// cues. Replay/ACK never appears here. This AFTER-only interface is NOT a
    /// previous-cell witness for E248; do not pass it as story partition proof.
    pub fn accepted_deltas(&self) -> impl Iterator<Item = &ReplicaDelta> {
        self.accepted_actions().filter_map(|action|action.delta.as_deref())
    }
    /// Exact actual committed local owner evidence in the identical order.
    /// A denied-before-command action has no delta; no ACK/replay is included.
    pub(crate) fn accepted_actions(&self)->impl Iterator<Item=&HostAction> {
        self.network_events.iter().filter_map(|event|match event {
            HostEvent::Heat(action)=>Some(action), _=>None,
        }).chain(self.local_action.iter().filter_map(|result|result.as_ref().ok()))
            .chain(self.configured_due_actions.iter()).filter(|action|action.delta.is_some())
    }
}

/// A durable resume FRONTIER paired to the exact global ForestSave. Neither
/// the normal solo file nor this witness alone can recreate a network epoch.
/// The save agent owns the file codec; this value contains no guest secret and
/// is private to the host checkpoint writer. A torn/mismatched pair fails closed.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct GlobalCoopResume {
    replica: ReplicaSnapshot,
    world: ForestWorldIdentity,
    wallet: ForestWallet,
}
impl GlobalCoopResume {
    /// Read-only checkpoint pairing hooks; the private host writer can compare
    /// exact sequence/world/wallet without opening or replaying a session.
    pub fn snapshot(&self) -> &ReplicaSnapshot {
        &self.replica
    }
    pub fn save_world(&self) -> &ForestWorldIdentity {
        &self.world
    }
    pub fn wallet(&self) -> &ForestWallet {
        &self.wallet
    }
}

#[derive(Resource)]
pub struct GlobalCoopHost {
    world: GlobalCoopWorld,
    network: PreviewCoopHost,
    economy: ForestEconomy,
}
impl GlobalCoopHost {
    /// The already validated actual compact wallet is the same one used by
    /// checkpoint capture and new receipts. No external spend/extended state
    /// can silently enter this direct tool-only network profile.
    fn validate_compact_wallet(frost:&FrostSurface,economy:&ForestEconomy)->Result<(),String>{
        if !frost.is_compact()||economy.compact_paid_area_bits().is_none()||economy.sandbox()||economy.configured_heat_enabled(){
            return Err("actual selected compact Host frost/wallet required".into());
        }
        let (wallet,catalog)=crate::global_save_adapter::capture_wallet_metadata(economy,false)?;
        wallet.validate_catalog(frost.thawed_area_m2(),0.,catalog)?;
        let owned:Vec<_>=(0..economy.tools().len()).filter(|&i|economy.is_owned(i)).collect();
        let subtotal=economy.persisted_tool_subtotal(&owned,economy.selected_index())?;
        let tolerance=64.*f64::EPSILON*wallet.spent.abs().max(subtotal.abs()).max(1.);
        if (wallet.spent-subtotal).abs()>tolerance{return Err("external spend cannot enter compact tool-only Host".into());}
        Ok(())
    }
    /// The distinct typed Extended route retains the already reconstructed
    /// complete wallet, including its validated external ledger. This adapter
    /// checks the actual compact representation, selected configured terms,
    /// canonical catalogue/gross arithmetic and real tool cost floor. The
    /// corresponding external spend receipts are the typed outer loader's
    /// responsibility; no raw numeric external spend is accepted here.
    fn validate_compact_extended_wallet(frost:&FrostSurface,economy:&ForestEconomy,
        identity:&ExtendedProfileIdentity,restored:bool)->Result<(),String>{
        if !identity.compact_network_storage()||!frost.is_compact()||economy.compact_paid_area_bits().is_none()
            ||economy.sandbox()||identity.configured_heat_enabled()!=economy.configured_heat_enabled(){
            return Err("actual selected compact Extended Host frost/wallet required".into());
        }
        let(wallet,catalog)=crate::global_save_adapter::capture_wallet_metadata(economy,identity.configured_heat_enabled())?;
        wallet.validate_catalog(frost.thawed_area_m2(),0.,catalog)?;
        let owned:Vec<_>=(0..economy.tools().len()).filter(|&i|economy.is_owned(i)).collect();
        let subtotal=economy.persisted_tool_subtotal(&owned,economy.selected_index())?;
        let tolerance=64.*f64::EPSILON*wallet.spent.abs().max(subtotal.abs()).max(1.);
        if wallet.spent<subtotal-tolerance||(!restored&&(wallet.spent-subtotal).abs()>tolerance){
            return Err("compact Extended wallet does not match actual tool spending floor/fresh state".into());
        }Ok(())
    }
    /// New session only. Transfers the sole authoritative fresh surface and
    /// economy into transport. Never silently reset a previously played/save
    /// epoch's command frontiers; use restore_resume for that.
    pub fn bind_fresh(
        address: SocketAddrV4,
        world: GlobalCoopWorld,
        profile: &GlobalSaveProfile,
        terrain: &ForestTerrain,
        frost: FrostSurface,
        economy: ForestEconomy,
    ) -> Result<Self, String> {
        Self::bind_fresh_scoped(address, world, profile, terrain, frost, economy, TransportScope::LocalOnly)
    }
    pub fn bind_fresh_scoped(
        address: SocketAddrV4, world: GlobalCoopWorld, profile: &GlobalSaveProfile,
        terrain: &ForestTerrain, frost: FrostSurface, economy: ForestEconomy, scope: TransportScope,
    ) -> Result<Self,String> {
        Self::bind_fresh_selected(address,world,profile,terrain,frost,economy,scope,false)
    }
    pub(crate) fn bind_fresh_local_split(world:GlobalCoopWorld,profile:&GlobalSaveProfile,terrain:&ForestTerrain,frost:FrostSurface,economy:ForestEconomy)->Result<Self,String>{
        Self::bind_fresh_selected(SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST,0),world,profile,terrain,frost,economy,TransportScope::LocalOnly,true)
    }
    fn bind_fresh_selected(address:SocketAddrV4,world:GlobalCoopWorld,profile:&GlobalSaveProfile,terrain:&ForestTerrain,
        frost:FrostSurface,economy:ForestEconomy,scope:TransportScope,local:bool)->Result<Self,String>{
        if !local{scope.validate_bind(address)?;}
        if world.extended.as_ref().is_some_and(ExtendedProfileIdentity::local_split_selected)!=local{return Err("foreign local/network Host role".into());}
        world.profile_ok(profile, &economy)?;
        if !world.terrain_ok(terrain)
            || !world.surface_ok(&frost)
            || frost.stored_tiles() != 0
            || economy.area() != 0.0
        {
            return Err("fresh global coop needs exact unplayed canonical globe authority".into());
        }
        let mut network=if world.compact_frost{
            if let Some(identity)=world.extended.as_ref(){
                Self::validate_compact_extended_wallet(&frost,&economy,identity,false)?;
                if local{PreviewCoopHost::bind_local_split(world.network,frost,&economy)?}
                else{PreviewCoopHost::bind_compact_extended_scoped(address,world.network,frost,&economy,scope,identity.configured_heat_enabled())?}
            }else{
                Self::validate_compact_wallet(&frost,&economy)?;
                PreviewCoopHost::bind_compact_scoped(address,world.network,frost,&economy,scope)?
            }
        }else{PreviewCoopHost::bind_scoped(address,world.network,frost,&economy,scope)?};
        if let Some(limits)=world.fleet_limits(){network.install_fleet_pose(limits.clone())?;}
        // Explicit v7 requests are accepted only on actual typed extended
        // hosts; old peers never request/receive optional stories.
        if world.extended.is_some()||world.compact_frost{network.install_story_support(world.network)?;}
        Ok(Self {
            world,
            network,
            economy,
        })
    }
    /// Consume the authoritative host reconstructed by the atomic checkpoint loader.
    pub fn restore_checkpoint(
        address: SocketAddrV4,
        world: GlobalCoopWorld,
        profile: &GlobalSaveProfile,
        terrain: &ForestTerrain,
        host: FrostHost,
        economy: ForestEconomy,
    ) -> Result<Self, String> {
        Self::restore_checkpoint_scoped(address, world, profile, terrain, host, economy, TransportScope::LocalOnly)
    }
    pub fn restore_checkpoint_scoped(
        address: SocketAddrV4, world: GlobalCoopWorld, profile: &GlobalSaveProfile,
        terrain: &ForestTerrain, host: FrostHost, economy: ForestEconomy, scope: TransportScope,
    ) -> Result<Self,String> {
        scope.validate_bind(address)?;
        world.profile_ok(profile, &economy)?;
        if world.story_settings.is_none()||!world.terrain_ok(terrain)||!world.surface_ok(host.surface()){
            return Err("foreign checkpoint globe coop authority".into());
        }
        if world.compact_frost{
            if world.extended.is_some(){return Err("compact Extended Host requires its separate typed restore route".into());}
            let meta=host.compact_metadata().map_err(|e|format!("compact Host metadata: {e:?}"))?;
            // restore_compact_host_scoped also validates the real detached
            // physical/correction frontier before opening the listener.
            if meta.world!=world.network||economy.compact_paid_area_bits()!=Some(meta.area.bits()){
                return Err("foreign compact checkpoint Host exact paid/world frontier".into());
            }
            Self::validate_compact_wallet(host.surface(),&economy)?;
            let mut network=PreviewCoopHost::restore_compact_host_scoped(address,host,&economy,scope)?;
            if let Some(limits)=world.fleet_limits(){network.install_fleet_pose(limits.clone())?;}
            network.install_story_support(world.network)?;
            return Ok(Self{world,network,economy});
        }
        let snapshot = host.snapshot();
        if snapshot.world!=world.network{return Err("foreign checkpoint globe coop authority".into());}
        let save = crate::global_save_adapter::capture_global_for_extended(
            profile, host.surface(), &economy,
            world.extended.as_ref().is_some_and(ExtendedProfileIdentity::configured_heat_enabled),
        )?;
        if save.frost != snapshot.frost
            || save.wallet.paid_area_m2.to_bits() != snapshot.authoritative_area_m2.to_bits()
        {
            return Err("checkpoint globe coop frost/paid area mismatch".into());
        }
        let mut network = PreviewCoopHost::restore_scoped(address, snapshot, &economy, scope)?;
        if let Some(limits)=world.fleet_limits(){network.install_fleet_pose(limits.clone())?;}
        // Explicit v7 requests are accepted only on actual typed extended
        // hosts; old peers never request/receive optional stories.
        if world.extended.is_some()||world.compact_frost{network.install_story_support(world.network)?;}
        Ok(Self {
            world,
            network,
            economy,
        })
    }
    /// Separate internal entry for the already validated detached compact
    /// Extended Host core from the outer typed checkpoint. The old public
    /// restore above cannot admit this external-ledger-capable profile.
    pub(crate) fn restore_compact_extended_checkpoint_scoped(address:SocketAddrV4,world:GlobalCoopWorld,
        profile:&GlobalSaveProfile,terrain:&ForestTerrain,host:FrostHost,economy:ForestEconomy,scope:TransportScope,
    )->Result<Self,String>{
        Self::restore_compact_extended_selected(address,world,profile,terrain,host,economy,scope,false)
    }
    pub(crate) fn restore_compact_extended_local_split(world:GlobalCoopWorld,profile:&GlobalSaveProfile,terrain:&ForestTerrain,
        host:FrostHost,economy:ForestEconomy)->Result<Self,String>{
        Self::restore_compact_extended_selected(SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST,0),world,profile,terrain,host,economy,TransportScope::LocalOnly,true)
    }
    fn restore_compact_extended_selected(address:SocketAddrV4,world:GlobalCoopWorld,profile:&GlobalSaveProfile,terrain:&ForestTerrain,
        host:FrostHost,economy:ForestEconomy,scope:TransportScope,local:bool)->Result<Self,String>{
        if !local{scope.validate_bind(address)?;}world.profile_ok(profile,&economy)?;
        let identity=world.extended.as_ref().filter(|i|i.compact_network_storage()&&i.local_split_selected()==local).ok_or("missing actual compact Extended Host role identity")?;
        if !world.compact_frost||world.story_settings.is_none()||!world.terrain_ok(terrain)||!world.surface_ok(host.surface()){
            return Err("foreign compact Extended checkpoint Host authority".into());
        }
        let meta=host.compact_metadata().map_err(|e|format!("compact Extended Host metadata: {e:?}"))?;
        if meta.world!=world.network||economy.compact_paid_area_bits()!=Some(meta.area.bits()){
            return Err("foreign compact Extended Host exact paid/world frontier".into());
        }
        Self::validate_compact_extended_wallet(host.surface(),&economy,identity,true)?;
        let mut network=if local{PreviewCoopHost::restore_local_split(host,&economy)?}
            else{PreviewCoopHost::restore_compact_extended_host_scoped(address,host,&economy,scope,identity.configured_heat_enabled())?};
        if let Some(limits)=world.fleet_limits(){network.install_fleet_pose(limits.clone())?;}
        network.install_story_support(world.network)?;
        Ok(Self{world,network,economy})
    }
    pub(crate) fn local_split_selected(&self)->bool{
        self.world.extended.as_ref().is_some_and(ExtendedProfileIdentity::local_split_selected)&&self.network.local_split_selected()
    }
    pub(crate) fn queue_local_partner_join(&mut self)->Result<(),String>{self.network.queue_local_partner_join()}
    pub(crate) fn queue_local_partner_leave(&mut self)->Result<(),String>{self.network.queue_local_partner_leave()}
    pub(crate) fn queue_local_partner_input(&mut self,movement:crate::global_movement::MovementInput,heat:bool,
        shop:Option<(crate::transport::EquipmentOrderKind,usize)>)->Result<(),String>{
        self.network.queue_local_partner_input(crate::transport::GuestMovementIntent{sequence:0,forward:movement.forward,right:movement.right,
            sprint:movement.sprint,crouch:movement.crouch,jump_pressed:movement.jump_pressed,yaw_rad:movement.yaw_rad,pitch_rad:movement.pitch_rad},heat,shop)
    }
    pub(crate) fn local_partner_equipment_snapshot(&self)->Option<crate::transport::EquipmentSnapshot>{self.network.local_partner_equipment_snapshot(&self.economy)}
    pub(crate) fn confirm_local_split_topology(&mut self,b:SessionBinding,c:crate::transport::HdCombinedTopologyChallenge,
        dynamic:crate::transport::HdCombinedDynamicFrontier)->Result<(),String>{
        if !self.local_split_selected(){return Err("foreign local split proof".into());}
        self.network.confirm_local_split_topology(b,c,dynamic)
    }
    pub(crate) fn enable_guest_action_v8(&mut self)->Result<(),String>{
        if self.world.extended.is_none(){return Err("V8 guest action requires actual extended world".into());}
        self.network.install_guest_action_support(self.world.network)
    }
    pub(crate) fn enable_guest_equipment_v9(&mut self)->Result<(),String>{
        if self.world.extended.is_none(){return Err("V9 equipment requires actual extended world".into());}
        self.network.install_guest_equipment(self.world.network)
    }
    pub(crate) fn enable_guest_equipment_v10(&mut self)->Result<(),String>{
        if !self.world.extended.as_ref().is_some_and(ExtendedProfileIdentity::configured_heat_enabled)||!self.economy.configured_heat_enabled(){
            return Err("V10 requires actual configured extended Host".into());}
        self.network.install_guest_configured_equipment(self.world.network)
    }
    pub(crate) fn enable_remote_host_breath_v11(&mut self)->Result<(),String>{
        if self.world.extended.is_none(){return Err("V11 Host observation requires actual extended network world".into());}
        self.network.install_remote_host_breath(self.world.network)
    }
    pub(crate) fn enable_remote_host_tools_v13(&mut self)->Result<(),String>{
        if !self.world.extended.as_ref().is_some_and(ExtendedProfileIdentity::world_time_enabled){return Err("V13 Host observation requires actual confirmed extended time".into());}
        self.network.install_remote_host_tools(self.world.network)
    }
    pub(crate) fn prepare_remote_host_tools(&mut self)->Option<RemoteHostToolEquipment>{self.network.prepare_remote_host_tools(&self.economy)}
    pub(crate) fn publish_remote_host_tools(&mut self,confirmed_frame:u64,events:&[RemoteHostToolEvent]){self.network.publish_remote_host_tools(&self.economy,confirmed_frame,events);}
    pub(crate) fn guest_equipment(&self,binding:SessionBinding)->Option<GuestEquipment>{self.network.guest_equipment(binding)}
    pub(crate) fn guest_configured_equipment(&self,binding:SessionBinding)->Option<GuestEquipment>{
        self.network.guest_configured_equipment_supported().then_some(())?;
        self.network.guest_equipment(binding).filter(|e|usize::from(e.index)>=DIRECT_COUNT)
    }
    pub(crate) fn publish_guest_configured_lifecycle(&mut self,binding:SessionBinding,event:ConfiguredLifecycle)->bool{
        self.network.publish_guest_configured_lifecycle(binding,event)
    }
    pub(crate) fn publish_guest_configured_clock(&mut self)->bool{self.network.publish_guest_configured_clock()}
    /// A frame-tail call after actual owner heat/mark/story and local shop.
    /// Only the current authenticated routed peer with positive scene time can
    /// debit/select. Read-only refresh remains possible on an idle frame.
    pub(crate) fn commit_guest_equipment_frame(&mut self,routed:Option<RoutedGuestView>,dt:f64,healthy:bool)->Result<bool,String>{
        if !self.network.guest_equipment_supported(){return Ok(false);}
        if self.world.extended.is_none(){return Err("foreign V9 equipment owner".into());}
        let allowed=routed.filter(|r|healthy&&dt.is_finite()&&dt>0.&&r.binding.world==self.world.network
            &&r.binding.peer==GUEST_PEER&&r.view.view.controls_enabled&&self.network.active_binding()==Some(r.binding)
            &&r.view.view.camera.origin_body.is_finite()&&r.view.view.camera.origin_body.length_squared()>0.
            &&r.view.view.camera.forward.is_finite()&&(r.view.view.camera.forward.length_squared()-1.).abs()<=1e-6
            &&r.view.eye_height_m.is_finite()&&(0.0..=3.0).contains(&r.view.eye_height_m)
            &&(!self.network.fleet_pose_capability()||self.network.fleet_peer_ready())
            &&self.network.guest_equipment(r.binding).is_some_and(|e|usize::from(e.index)==r.tool_index))
            .map(|r|r.binding);
        let before=self.economy.persistence_terms().2;
        let owned=|e:&ForestEconomy|(0..EQUIPMENT_IDS.len()).fold(0u16,|mask,i|mask|((e.is_owned(i) as u16)<<i));
        let before_owned=owned(&self.economy);
        self.network.commit_guest_equipment_frame(&mut self.economy,allowed)?;
        Ok(self.economy.persistence_terms().2.to_bits()!=before.to_bits()||owned(&self.economy)!=before_owned)
    }
    /// V14 is an explicit matching-build opt-in for the actual compact
    /// Extended world only. It never grants Guest industry or wallet access.
    /// V15 mandatory structural lane only on the exact selected compact
    /// Extended world. No new default or implication from optional V14.
    pub(crate) fn enable_industry_topology_v15(&mut self)->Result<(),String>{
        if !self.world.compact_frost||!self.world.extended.as_ref().is_some_and(|i|i.compact_network_storage()&&i.world_time_enabled()&&i.industry_topology_v15()){
            return Err("V15 requires actual immutable selected compact Extended Host topology profile".into());
        }
        if self.world.extended.as_ref().is_some_and(|i|i.paged_ground_selected()&&!i.local_split_selected()){
            self.network.install_paged_ground_support(self.world.network)?;
        }
        if self.world.extended.as_ref().is_some_and(|i|i.hd_combined_network_terms().is_some()){
            self.network.install_hd_combined_topology_support(self.world.network,self.world.extended.as_ref().is_some_and(ExtendedProfileIdentity::topology_mutation_selected))
        }else{self.network.install_industry_topology_support(self.world.network)}
    }
    pub(crate) fn industry_topology_locked(&self)->bool{self.network.industry_topology_locked()}
    pub(crate) fn reject_hd_unadmitted_spawn(&mut self,binding:SessionBinding)->Result<(),String>{
        if binding.world!=self.world.network||!self.world.extended.as_ref().is_some_and(|i|i.hd_network_scene_selection().is_some()){
            return Err("foreign original HD spawn refusal".into());
        }
        self.network.reject_unadmitted_spawn(binding)
    }
    pub(crate) fn industry_topology_active_binding(&self)->Option<SessionBinding>{self.network.active_binding()}
    pub(crate) fn industry_topology_control_ready(&self,binding:SessionBinding)->bool{
        self.network.industry_topology_control_ready(binding)
    }
    pub(crate) fn hd_combined_topology_offer_needed(&self)->Option<SessionBinding>{
        self.world.extended.as_ref()?.hd_combined_network_terms()?;self.network.hd_combined_topology_offer_needed()
    }
    pub(crate) fn offered_hd_combined_topology(&self)->Option<(SessionBinding,crate::transport::HdCombinedTopologyChallenge)>{
        self.world.extended.as_ref()?.hd_combined_network_terms()?;self.network.offered_hd_combined_topology()
    }
    pub(crate) fn pending_hd_combined_topology_ack(&self)->Option<(SessionBinding,crate::transport::HdCombinedTopologyChallenge)>{
        self.world.extended.as_ref()?.hd_combined_network_terms()?;self.network.pending_hd_combined_topology_ack()
    }
    pub(crate) fn publish_hd_combined_topology_offer(&mut self,binding:SessionBinding,source:u64,frame:u64,revision:u64,stamp:u64,
        station:crate::transport::CombinedStationRead,industry:Vec<u8>)->Result<bool,String>{
        let selected_version=if self.world.extended.as_ref().and_then(ExtendedProfileIdentity::hd_combined_generator_network_terms).is_some(){2}else{1};
        if self.hd_combined_topology_offer_needed()!=Some(binding)||crate::transport::industry_view_body_version(&industry)!=Some(selected_version){
            return Err("foreign current selected combined Host offer/schema".into());
        }
        self.network.publish_hd_combined_topology_offer(binding,source,frame,revision,stamp,station,industry)
    }
    pub(crate) fn publish_hd_combined_dynamic(&mut self,frame:crate::transport::HdCombinedDynamicFrame)->Result<bool,String>{
        if self.world.extended.as_ref().is_none_or(|i|i.hd_combined_network_terms().is_none()){return Err("foreign actual combined Host dynamic source".into());}
        self.network.publish_hd_combined_dynamic(frame)
    }
    pub(crate) fn hd_combined_dynamic_current_sent(&self)->Option<&crate::transport::HdCombinedDynamicFrame>{
        self.world.extended.as_ref()?.hd_combined_network_terms()?;self.network.hd_combined_dynamic_current_sent()
    }
    pub(crate) fn hd_combined_dynamic_acknowledged(&self,binding:SessionBinding,c:crate::transport::HdCombinedTopologyChallenge)->bool{
        self.world.extended.as_ref().is_some_and(|i|i.hd_combined_network_terms().is_some())&&self.network.hd_combined_dynamic_acknowledged(binding,c)
    }
    pub(crate) fn grant_hd_combined_topology(&mut self,binding:SessionBinding,c:crate::transport::HdCombinedTopologyChallenge,revision:u64,stamp:u64)->Result<bool,String>{
        if self.world.extended.as_ref().is_none_or(|i|i.hd_combined_network_terms().is_none()){return Err("foreign current combined Host Grant".into());}
        self.network.grant_hd_combined_topology(binding,c,revision,stamp)
    }
    pub(crate) fn revoke_hd_combined_topology(&mut self,binding:SessionBinding)->Result<bool,String>{
        if self.world.extended.as_ref().is_none_or(|i|i.hd_combined_network_terms().is_none()){return Err("foreign current selected combined Host revoke".into());}
        self.network.revoke_hd_combined_topology(binding)
    }
    pub(crate) fn prepare_paged_ground(&mut self)->Result<bool,String>{self.network.prepare_paged_ground()}
    pub(crate) fn abort_paged_aux(&mut self,binding:SessionBinding)->Result<(),String>{self.network.abort_paged_aux(binding)}
    pub(crate) fn paged_sender(&self)->Option<&crate::transport::global_paged_replica::PagedReplicaSender>{self.network.paged_sender()}
    pub(crate) fn paged_ground_seal(&self)->Option<crate::transport::global_paged_replica::PagedFrostSeal>{self.network.paged_ground_seal()}
    pub(crate) fn take_paged_aux(&mut self)->Option<Vec<u8>>{self.network.take_paged_aux()}
    pub(crate) fn send_paged_aux(&self,bytes:&[u8])->Result<bool,String>{self.network.send_paged_aux(bytes)}
    pub(crate) fn release_paged_aux(&mut self,ground:crate::transport::global_paged_replica::PagedTransfer)->Result<(),String>{self.network.release_paged_aux(ground)}
    pub(crate) fn paged_live(&self)->bool{self.network.paged_live()}
    pub(crate) fn request_paged_resnapshot(&mut self)->Result<(),String>{self.network.request_paged_resnapshot()}
    pub(crate) fn restart_paged_ground(&mut self)->Result<(),String>{self.network.request_paged_resnapshot()}
    pub(crate) fn paged_active_binding(&self)->Option<SessionBinding>{self.network.paged_live().then(||self.network.active_binding()).flatten()}
    pub(crate) fn send_paged_object_delta(&self,bytes:&[u8])->Result<bool,String>{self.network.send_paged_object_delta(bytes)}
    pub(crate) fn begin_hd_combined_quiesce(&mut self,b:SessionBinding)->Result<crate::transport::HdCombinedQuiesce,String>{
        if !self.world.extended.as_ref().is_some_and(ExtendedProfileIdentity::topology_mutation_selected){return Err("actual selected V23 Host mutation profile missing".into());}
        self.network.begin_hd_combined_quiesce(b)
    }
    pub(crate) fn hd_combined_quiesce(&self)->Option<(SessionBinding,crate::transport::HdCombinedQuiesce,bool)>{
        self.world.extended.as_ref().filter(|i|i.topology_mutation_selected())?;self.network.hd_combined_quiesce()
    }
    pub(crate) fn finish_hd_combined_quiesce(&mut self,b:SessionBinding,q:crate::transport::HdCombinedQuiesce,require_ack:bool)->Result<(),String>{
        if !self.world.extended.as_ref().is_some_and(ExtendedProfileIdentity::topology_mutation_selected){return Err("actual selected V23 Host mutation profile missing".into());}
        self.network.finish_hd_combined_quiesce(b,q,require_ack)
    }
    pub(crate) fn industry_topology_offer_needed(&self)->Option<SessionBinding>{self.network.industry_topology_offer_needed()}
    pub(crate) fn publish_industry_topology_offer(&mut self,binding:SessionBinding,stamp:u64,body:Vec<u8>)->Result<bool,String>{
        self.network.publish_industry_topology_offer(binding,stamp,body)
    }
    pub(crate) fn pending_industry_topology_ack(&self)->Option<(SessionBinding,crate::transport::IndustryTopologyChallenge)>{
        self.network.pending_industry_topology_ack()
    }
    pub(crate) fn grant_industry_topology(&mut self,binding:SessionBinding,c:crate::transport::IndustryTopologyChallenge,
        current_revision:u64,current_stamp:u64)->Result<bool,String>{
        self.network.grant_industry_topology(binding,c,current_revision,current_stamp)
    }
    pub(crate) fn revoke_industry_topology(&mut self,binding:SessionBinding)->Result<bool,String>{
        self.network.revoke_industry_topology(binding)
    }
    pub(crate) fn enable_industry_view_v14(&mut self)->Result<(),String>{
        if !self.world.compact_frost||!self.world.extended.as_ref().is_some_and(|i|i.compact_network_storage()&&i.world_time_enabled()){
            return Err("V14 requires actual compact Extended Host and canonical WorldTime".into());
        }
        self.network.install_industry_view_support(self.world.network)
    }
    pub(crate) fn take_industry_view_request(&mut self)->Option<SessionBinding>{
        if !self.world.compact_frost||!self.world.extended.as_ref().is_some_and(|i|i.compact_network_storage()&&i.world_time_enabled()){
            return None;
        }
        self.network.take_industry_view_request()
    }
    pub(crate) fn send_industry_view(&mut self,binding:SessionBinding,body:Vec<u8>)->Result<bool,String>{
        if !self.world.compact_frost||!self.world.extended.as_ref().is_some_and(|i|i.compact_network_storage()&&i.world_time_enabled()){
            return Err("V14 requires actual selected compact Extended Host".into());
        }
        let selected_version=if self.world.extended.as_ref().and_then(ExtendedProfileIdentity::hd_combined_generator_network_terms).is_some(){2}else{1};
        if crate::transport::industry_view_body_version(&body)!=Some(selected_version){return Err("foreign actual selected industry view schema".into());}
        self.network.send_industry_view(binding,body)
    }
    pub(crate) fn take_story_request(&mut self)->Option<SessionBinding>{
        if self.world.extended.is_none()&&!self.world.compact_frost{return None;}
        self.network.take_story_request()
    }
    pub(crate) fn send_story_snapshot(&mut self,binding:SessionBinding,bytes:Vec<u8>)->Result<bool,String>{
        if self.world.extended.is_none()&&!self.world.compact_frost{return Err("story transport requires selected extended or compact world".into());}
        self.network.send_story_snapshot(binding,bytes)
    }
    pub(crate) fn fleet_pose_capability(&self)->bool{self.network.fleet_pose_capability()}
    pub(crate) fn fleet_peer_ready(&self)->bool{self.network.fleet_peer_ready()}
    /// Real Host control tick and authenticated peer foot movement, plus the
    /// actual single Fleet's host seat/chassis read. Sequence and data bounds
    /// are enforced in the existing authenticated v6 bounded pose slot.
    pub(crate) fn publish_fleet_pose(&mut self,host_tick:u64,confirmed_frame:u64,object_revision:u64,
        host:HostPresence,vehicle:Option<FleetRigPose>,guest:PeerPoseSnapshot)->Result<bool,String>{
        if !self.fleet_pose_capability(){return Err("fleet pose not selected by actual profile".into());}
        if self.network.active_binding()!=Some(guest.binding)||guest.simulated_tick!=Some(host_tick){return Ok(false);}
        let guest_body=body_pose_from_peer(&guest);
        if !body_pose_world_ok(&self.world,&guest_body){return Err("foreign real fleet guest foot body".into());}
        let pose=FleetPoseFrame{sequence:0,host_tick,confirmed_frame,source_sequence:self.sequence(),object_revision,
            guest_accepted_through:guest.accepted_through,guest_simulated_through:guest.simulated_through,
            host,guest:guest_body,vehicle};
        self.network.publish_fleet_pose(guest.binding,pose)
    }
    /// Native controls supply actual host movement and authenticated peer
    /// simulation from the same host tick. No client pose, time or authority.
    pub fn publish_pose(
        &mut self,
        host_tick: u64,
        host: BodyPose,
        guest: PeerPoseSnapshot,
    ) -> Result<bool, String> {
        if self.fleet_pose_capability(){return Ok(false);}
        if self.network.active_binding() != Some(guest.binding)
            || guest.simulated_tick != Some(host_tick)
        {
            return Ok(false);
        }
        let guest_body = body_pose(
            guest.foot_body,
            guest.heading,
            guest.camera,
            guest.grounded,
            guest.crouched,
        );
        if !body_pose_world_ok(&self.world, &host) || !body_pose_world_ok(&self.world, &guest_body)
        {
            return Err("foreign globe pose radius".into());
        }
        self.network.publish_pose(
            guest.binding,
            HostPoseSnapshot {
                sequence: 0,
                host_tick,
                guest_accepted_through: guest.accepted_through,
                guest_simulated_through: guest.simulated_through,
                host,
                guest: guest_body,
            },
        )
    }
    pub fn object_replication_requested(&self) -> bool {
        self.network.object_replication_requested()
    }
    pub fn object_sent_frontier(&self) -> Option<(u64, u64)> {
        self.network.object_sent_frontier()
    }
    /// Existing host only; caller reads canonical GlobalObjectMarks snapshot,
    /// publishes after opt-in and keeps the last successfully enqueued state.
    pub fn publish_object_snapshot(
        &mut self,
        binding: SessionBinding,
        snapshot: &ObjectMarkSnapshot,
    ) -> Result<bool, String> {
        if self.network.active_binding().is_some_and(|b| b != binding) {
            return Err("foreign object session binding".into());
        }
        if !self.network.object_replication_requested() {
            return Ok(false);
        }
        self.network
            .publish_object_snapshot(binding, object_snapshot_to_wire(snapshot)?)
    }
    pub fn publish_object_delta(
        &mut self,
        binding: SessionBinding,
        delta: ObjectWireDelta,
    ) -> Result<bool, String> {
        self.network.publish_object_delta(binding, delta)
    }
    pub(crate) fn publish_world_time(&mut self, state: crate::global_world_time::WorldTimeSnapshot, force_latest:bool) -> Result<bool, String> {
        self.network.publish_world_time(state,force_latest)
    }
    pub fn join_ticket(&self) -> JoinTicket {
        self.network.join_ticket()
    }
    pub fn world(&self) -> &GlobalCoopWorld {
        &self.world
    }
    pub fn surface(&self) -> &FrostSurface {
        self.network.surface()
    }
    pub fn economy(&self) -> &ForestEconomy {
        &self.economy
    }
    /// Bridge already checked the actual session's pending configured work.
    /// This thin host hook changes only the existing single economy's
    /// effective accepted heat terms, never the wallet or a guest state.
    pub(crate) fn install_research_heat_factors(&mut self,world:WorldIdentity,factors:ResearchHeatFactors)->Result<(),String>{
        if self.world.network()!=world||self.world.extended.as_ref().is_none_or(|id|!id.research_enabled()) {
            return Err("foreign or non-research host heat effect install".into());
        }
        self.economy.install_research_heat_factors(factors)
    }
    pub(crate) fn commit_external_ground(&mut self,center:DVec3,radius_m:f64,budget_m2:f64,
        observe:impl FnOnce(&FrostSurface,&ReplicaDelta,&BeforeTiles,&ForestEconomy),
    )->Result<HostAction,String>{
        if self.world.extended.is_none(){return Err("legacy host cannot accept external schema-3 ground offer".into());}
        self.network.commit_external_ground(&mut self.economy,center,radius_m,budget_m2,observe)
    }
    pub(crate) fn with_extended_wallet<T>(&mut self, f:impl FnOnce(&mut ExternalWalletDebit<'_>)->Result<T,String>)->Result<T,String> {
        if self.world.extended.is_none() { return Err("legacy host cannot debit an extended ledger".into()); }
        let mut debit=ExternalWalletDebit::new(&mut self.economy,self.world.network)?;
        f(&mut debit)
    }
    pub fn sequence(&self) -> u64 {
        self.network.sequence()
    }
    /// Historical leaf snapshot API. Selected compact consumers must use the
    /// borrowed exact compact authority instead of expanding clear tiles.
    pub fn snapshot(&self) -> ReplicaSnapshot {
        self.network.snapshot()
    }
    pub(crate) fn compact_authority(&self)->Option<&FrostHost>{
        self.world.compact_frost.then_some(())?;
        self.network.compact_authority()
    }
    /// Every peer earns into this actual host wallet. Only a trusted host-side
    /// shop permission can debit it. Guest selection is separate host-managed
    /// equipment (TrustedGuestView), not a mutable guest-side economy.
    pub fn purchase(&mut self, index: usize, host_shop_allowed: bool) -> Result<bool, String> {
        if !host_shop_allowed {
            return Err("global coop host shop access denied".into());
        }
        self.economy.purchase(index)
    }
    pub fn select_host(&mut self, index: usize, host_shop_allowed: bool) -> Result<(), String> {
        if !host_shop_allowed || !self.economy.select(index) {
            return Err("global coop host tool access denied".into());
        }
        Ok(())
    }

    /// Network and local tool adaptation, with NO preview solo tick_heat call.
    /// Trusted guest aim is refreshed before polling; connection changes clear
    /// it inside PreviewCoopHost. Resolve host contact only after guest changes,
    /// so the ray meets the actual receded surface rather than an old hit.
    /// A positive pulse is always created by PreviewCoopHost's own gate.
    pub fn tick(
        &mut self,
        terrain: &ForestTerrain,
        input: HostFrameInput,
        simulated_dt_s: f64,
    ) -> Result<HostFrameResult, String> {
        self.tick_inner(terrain, input, simulated_dt_s, &mut None)
    }

    /// Opt-in host-only synchronous exact E248 witness. The existing transport
    /// observes every *new accepted* command (including zero-area/denied
    /// commands) after the wallet credit and before the next accepted mutation.
    /// Retries/replay/ACK/Welcome are never observed. The observer is not the
    /// payout owner, must not mutate frost or economy, and may capture errors
    /// for the caller to stop future gameplay without pretending rollback.
    pub fn tick_observed(
        &mut self,
        terrain: &ForestTerrain,
        input: HostFrameInput,
        simulated_dt_s: f64,
        mut observe: impl FnMut(&FrostSurface, &ReplicaDelta, &BeforeTiles),
    ) -> Result<HostFrameResult, String> {
        self.tick_inner(terrain, input, simulated_dt_s, &mut Some(&mut observe))
    }
    fn tick_inner(
        &mut self,
        terrain: &ForestTerrain,
        input: HostFrameInput,
        simulated_dt_s: f64,
        observe: &mut Option<&mut dyn FnMut(&FrostSurface, &ReplicaDelta, &BeforeTiles)>,
    ) -> Result<HostFrameResult, String> {
        if !self.world.terrain_ok(terrain) {
            return Err("foreign global coop terrain".into());
        }
        if !simulated_dt_s.is_finite() || simulated_dt_s < 0.0 {
            return Err("invalid global coop frame time".into());
        }
        let dt = simulated_dt_s.min(MAX_FRAME_SECONDS);
        let guest = input.guest.and_then(|g| {
            trusted_aim(
                &self.world,
                terrain,
                self.network.surface(),
                &self.economy,
                g.view,
                g.tool_index,
            )
        });
        self.network
            .set_peer_aim(GUEST_PEER, guest.map(|(aim, _)| aim))?;
        let events = if let Some(observer) = observe.as_deref_mut() {
            self.network.poll_observed(dt, &mut self.economy, observer)
        } else {
            self.network.poll(dt, &mut self.economy)
        };
        let local = input.host.and_then(|view| {
            trusted_aim(
                &self.world,
                terrain,
                self.network.surface(),
                &self.economy,
                view,
                self.economy.selected_index(),
            )
        });
        self.network
            .set_peer_aim(HOST_PEER, local.map(|(aim, _)| aim))?;
        let local_action =
            if input.host_heat_held && !events.iter().any(|e| matches!(e, HostEvent::Error(_))) {
                local.map(|(aim, _)| {
                    if let Some(observer) = observe.as_deref_mut() {
                        self.network.submit_local_observed(
                            &mut self.economy,
                            aim.ground_direction,
                            observer,
                        )
                    } else {
                        self.network
                            .submit_local(&mut self.economy, aim.ground_direction)
                    }
                })
            } else {
                None
            };
        Ok(HostFrameResult {
            network_events: events,
            authenticated_binding:self.network.active_binding(),
            local_action,
            configured_due_actions: Vec::new(),
            guest_contact: guest.map(|(_, hit)| hit),
            host_contact: local.map(|(_, hit)| hit),
        })
    }

    /// Real object OR ground through the existing single host cadence and
    /// authenticated command frontier. No runtime/economy.tick_heat in parallel.
    /// Object callback sees only immutable frost + exact consumed pulse; paid
    /// ground remains exclusively FrostHost/ForestEconomy with usual witness.
    pub fn tick_routed_observed(
        &mut self,
        terrain: &ForestTerrain,
        input: RoutedHostFrameInput,
        simulated_dt_s: f64,
        owner: &mut dyn GlobalRoutedHeat,
        mut observe: impl FnMut(&FrostSurface, &ReplicaDelta, &BeforeTiles),
    ) -> Result<HostFrameResult, String> {
        if !self.world.terrain_ok(terrain) {
            return Err("foreign global coop terrain".into());
        }
        if !simulated_dt_s.is_finite() || simulated_dt_s < 0. {
            return Err("invalid global coop frame time".into());
        }
        let dt = simulated_dt_s.min(MAX_FRAME_SECONDS);
        // Clear legacy cached aims so switching paths cannot reuse old ground
        // geometry. Trusted current per-command resolver owns this frame only.
        self.network.set_peer_aim(HOST_PEER, None)?;
        self.network.set_peer_aim(GUEST_PEER, None)?;
        let mut router = GlobalRouteBridge {
            world: &self.world,
            terrain,
            input,
            owner: &mut *owner,
            last_object: None,
            last_configured: None,
            last_configured_no_contact:None,
            local_activation_enabled:dt>0.,
            direct_action_selected:self.network.guest_action_supported(),last_guest_action:None,
            host_observer_selected:self.network.remote_host_breath_observing(),last_host_action:None,
            host_tools_observer_selected:self.network.remote_host_tools_observing(),
            equipment_selected:input.guest.and_then(|g|self.network.guest_equipment(g.binding).map(|e|(g.binding,e))),
            equipment_configured:self.network.guest_configured_equipment_supported(),
            guest_ground: None,
            host_ground: None,
        };
        let events =
            self.network
                .poll_routed_observed(dt, &mut self.economy, &mut router, &mut observe);
        let local_action = if input.host_heat_held
            && input.host.is_some()
            && !events.iter().any(|e| matches!(e, HostEvent::Error(_)))
        {
            Some(self.network.submit_local_routed_observed(
                &mut self.economy,
                &mut router,
                &mut observe,
            ))
        } else {
            None
        };
        let guest_contact=router.guest_ground;
        let host_contact=router.host_ground;
        drop(router);
        let mut configured_due_actions=Vec::new();
        if dt>0.0 && !events.iter().any(|e|matches!(e,HostEvent::Error(_)))
            && !local_action.as_ref().is_some_and(Result::is_err)
        {
            // Same host clock and immutable owner scene read. Commit each due
            // ground delta before asking the owner for the next overlapping one.
            let mut due_input=input;
            // The same poll may have revoked/resynced an authenticated V15
            // peer while its earlier accepted configured effect was waiting.
            // Remove the real guest route BEFORE due object/ground mutation;
            // the existing owner's synchronize cancels that actor's queue.
            if due_input.guest.is_some_and(|g|Some(g.binding)!=self.network.active_binding()
                ||!self.network.industry_topology_control_ready(g.binding)) {
                due_input.guest=None;
            }
            for _ in 0..64 {
                owner.current_configured_source(self.network.sequence());
                let Some(completion)=owner.next_configured_due(
                    due_input,self.network.surface(),&self.economy,self.network.configured_owner_now_s(),
                )? else {break;};
                if let HostConfiguredCompletion::Ground{accepted,contact,visual}=completion {
                    let action=self.network.commit_due_configured_ground(
                        &mut self.economy,accepted,contact.direction,&mut observe,
                    )?;
                    owner.configured_ground_receipt(visual,contact,&action,self.network.configured_owner_now_s());
                    configured_due_actions.push(action);
                }
            }
        }
        Ok(HostFrameResult {
            network_events: events,
            authenticated_binding:self.network.active_binding(),
            local_action,
            configured_due_actions,
            guest_contact,
            host_contact,
        })
    }
    /// Capture one immutable host tick into a global save and separate exact
    /// network-frontier witness. Do not write old local preview identity here.
    pub fn capture_resume(
        &self,
        profile: &GlobalSaveProfile,
    ) -> Result<(ForestSave, GlobalCoopResume), String> {
        if self.world.compact_frost{return Err("compact authority requires typed compact checkpoint capture".into());}
        if self.world.extended.is_some(){return Err("extended authority requires schema-3 capture".into());}
        self.world.profile_ok(profile, &self.economy)?;
        let save = capture_global(profile, self.surface(), &self.economy)?;
        let replica = self.snapshot();
        if replica.frost != save.frost
            || replica.authoritative_area_m2.to_bits() != save.wallet.paid_area_m2.to_bits()
        {
            return Err("global coop save diverges from exact authoritative frontier".into());
        }
        let resume = GlobalCoopResume {
            replica,
            world: save.world.clone(),
            wallet: save.wallet.clone(),
        };
        Ok((save, resume))
    }
    /// Use the validated global-save adapter's actual loaded state. Recreate
    /// its normalized wallet/frost from the result and compare exact identity,
    /// full mask, wallet, session profile and ledger BEFORE socket creation.
    pub fn restore_resume(
        address: SocketAddrV4,
        world: GlobalCoopWorld,
        profile: &GlobalSaveProfile,
        terrain: &ForestTerrain,
        resume: GlobalCoopResume,
        loaded: LoadedGlobal,
    ) -> Result<Self, String> {
        if world.compact_frost{return Err("legacy resume cannot migrate compact authority".into());}
        if world.extended.is_some(){return Err("legacy resume cannot migrate extended authority".into());}
        world.profile_ok(profile, &loaded.economy)?;
        if !world.terrain_ok(terrain)
            || !world.surface_ok(&loaded.frost)
            || resume.replica.world != world.network
            || resume.world != world.save_world
        {
            return Err("foreign global coop resume terrain/world/profile".into());
        }
        let save = capture_global(profile, &loaded.frost, &loaded.economy)?;
        if save.world != resume.world
            || save.wallet != resume.wallet
            || save.frost != resume.replica.frost
            || resume.replica.authoritative_area_m2.to_bits() != loaded.paid_area_m2.to_bits()
            || save.wallet.paid_area_m2.to_bits() != loaded.paid_area_m2.to_bits()
        {
            return Err(
                "global coop saved mask/wallet does not match exact network frontier".into(),
            );
        }
        let mut network = PreviewCoopHost::restore(address, resume.replica, &loaded.economy)?;
        if let Some(limits)=world.fleet_limits(){network.install_fleet_pose(limits.clone())?;}
        // Explicit v7 requests are accepted only on actual typed extended
        // hosts; old peers never request/receive optional stories.
        if world.extended.is_some()||world.compact_frost{network.install_story_support(world.network)?;}
        Ok(Self {
            world,
            network,
            economy: loaded.economy,
        })
    }
}

/// Local renderer invalidation from the real applied replica only. No wire
/// contract, heat, payout, or guest-side mutable frost authority is added.
#[derive(Debug, PartialEq, Eq)]
pub enum GuestFrostUpdate {
    Unchanged,
    /// Sorted, distinct canonical tile keys within this one poll.
    ChangedKeys(Vec<FrostTileKey>),
    /// Welcome/recovery/disconnect, impossible frontier, or excessive union:
    /// rebuild the bounded visible scene from the current real replica.
    Full,
}
// Same address count ceiling as the existing dirty renderer; no count grows
// with total paid area or retained history of this connection.
const MAX_GUEST_DIRTY_KEYS: usize = 400_000;
fn guest_frost_update(
    before: (Option<u64>, Option<u64>), after: (Option<u64>, Option<u64>),
    events: &[GuestEvent],
) -> GuestFrostUpdate {
    if before.0 != after.0 || events.iter().any(|e| matches!(e,
        GuestEvent::Ready(_) | GuestEvent::Recovered { .. } | GuestEvent::Disconnected(_) | GuestEvent::Error(_))) {
        return GuestFrostUpdate::Full;
    }
    let mut frontier = before.1;
    let mut keys = BTreeSet::new();
    for event in events {
        let GuestEvent::Delta { sequence, changed_tiles, .. } = event else { continue };
        // Every Applied event, including zero-key accepted commands, must be
        // consecutive within the same still authenticated session.
        if before.0.is_none() || frontier.and_then(|seq| seq.checked_add(1)) != Some(*sequence) {
            return GuestFrostUpdate::Full;
        }
        frontier = Some(*sequence);
        for &key in changed_tiles {
            if keys.len() >= MAX_GUEST_DIRTY_KEYS && !keys.contains(&key) {
                return GuestFrostUpdate::Full;
            }
            keys.insert(key);
        }
    }
    if frontier != after.1 { return GuestFrostUpdate::Full; }
    if keys.is_empty() { GuestFrostUpdate::Unchanged }
    else { GuestFrostUpdate::ChangedKeys(keys.into_iter().collect()) }
}
#[derive(Debug)]
pub struct GuestFrameResult {
    pub events: Vec<GuestEvent>,
    /// Legacy coarse invalidation for old callers. New rendering consumes the
    /// precise `frost_update` so action-only sequence steps do not rebuild.
    pub refresh_visible_frost: bool,
    pub frost_update: GuestFrostUpdate,
}
#[derive(Resource)]
pub struct GlobalCoopGuest {
    world: GlobalCoopWorld,
    network: PreviewCoopGuest,
}
impl GlobalCoopGuest {
    pub fn connect(world: GlobalCoopWorld, ticket: JoinTicket) -> Result<Self, String> {
        if world.network != ticket.world||world.extended.as_ref().is_some_and(ExtendedProfileIdentity::local_split_selected) {
            return Err("foreign global coop join ticket/local-only authority".into());
        }
        let mut network=if world.compact_frost{
            PreviewCoopGuest::connect_compact(ticket,world.save_world.radius_m,world.face_resolution)?
        }else{PreviewCoopGuest::connect(ticket)?};
        if let Some(limits)=world.fleet_limits(){network.install_fleet_pose(limits.clone())?;}
        Ok(Self {world,network})
    }
    pub fn reconnect(&mut self, ticket: JoinTicket) -> Result<(), String> {
        if self.world.network != ticket.world {
            return Err("foreign global coop rejoin ticket".into());
        }
        self.network.reconnect(ticket)
    }
    pub fn disconnect(&mut self) {
        self.network.disconnect();
    }
    pub fn world(&self) -> &GlobalCoopWorld {
        &self.world
    }
    /// No stale old-session mask is presented as current while disconnected;
    /// same-world rejoin freezes visible state until validated Welcome.
    pub fn surface(&self) -> Option<&FrostSurface> {
        self.network.binding()?;
        self.network.surface().filter(|f| self.world.surface_ok(f))
    }
    pub(crate) fn recovering(&self)->bool{self.network.recovering()}
    pub fn sequence(&self) -> Option<u64> {
        self.surface()?;
        self.network.sequence()
    }
    pub fn area_m2(&self) -> Option<f64> {
        self.surface()?;
        self.network.area_m2()
    }
    pub fn session(&self) -> Option<u64> {
        self.surface()?;
        Some(self.network.binding()?.session)
    }
    pub(crate) fn enable_guest_action_v8(&mut self)->Result<(),String>{
        if self.world.extended.is_none(){return Err("V8 guest action requires actual extended world".into());}
        self.network.install_guest_action_support(self.world.network)
    }
    pub(crate) fn guest_action_opted(&self)->bool{self.network.action_opted()}
    pub(crate) fn guest_action_ready(&self)->bool{self.surface().is_some()&&self.network.action_ready()}
    pub(crate) fn guest_action_unsupported(&self)->bool{self.network.action_unsupported()}
    pub(crate) fn request_action_support(&mut self)->Result<(),String>{self.network.request_action_support()}
    pub(crate) fn request_guest_action(&mut self,hint:ActionHint)->Result<Option<u64>,String>{
        if !self.guest_action_ready(){return Ok(None);}
        self.network.send_action(hint).map(Some)
    }
    pub(crate) fn enable_guest_equipment_v9(&mut self)->Result<(),String>{
        if self.world.extended.is_none(){return Err("V9 equipment requires actual extended world".into());}
        self.network.install_guest_equipment(self.world.network)
    }
    pub(crate) fn enable_guest_equipment_v10(&mut self)->Result<(),String>{
        if !self.world.extended.as_ref().is_some_and(ExtendedProfileIdentity::configured_heat_enabled){
            return Err("V10 requires actual configured extended Guest".into());}
        self.network.install_guest_configured_equipment(self.world.network)
    }
    pub(crate) fn enable_remote_host_breath_v11(&mut self)->Result<(),String>{
        if self.world.extended.is_none(){return Err("V11 Guest observation requires actual extended network world".into());}
        self.network.install_remote_host_breath(self.world.network)
    }
    pub(crate) fn enable_remote_host_tools_v13(&mut self)->Result<(),String>{
        if !self.world.extended.as_ref().is_some_and(ExtendedProfileIdentity::world_time_enabled){return Err("V13 Guest observation requires actual confirmed extended time".into());}
        self.network.install_remote_host_tools(self.world.network)
    }
    pub(crate) fn remote_host_tools_opted(&self)->bool{self.network.remote_host_tools_opted()}
    pub(crate) fn remote_host_tools_ready(&self)->bool{self.surface().is_some()&&self.network.remote_host_tools_ready()}
    pub(crate) fn remote_host_tools_unsupported(&self)->bool{self.network.remote_host_tools_unsupported()}
    pub(crate) fn remote_host_tool_stamp(&self)->Option<(SessionBinding,RemoteHostToolStamp)>{self.surface()?;self.network.remote_host_tool_stamp()}
    pub(crate) fn request_remote_host_tools(&mut self)->Result<(),String>{self.network.request_remote_host_tools()}
    pub(crate) fn remote_host_breath_opted(&self)->bool{self.network.remote_host_breath_opted()}
    pub(crate) fn remote_host_breath_ready(&self)->bool{self.surface().is_some()&&self.network.remote_host_breath_ready()}
    pub(crate) fn remote_host_breath_unsupported(&self)->bool{self.network.remote_host_breath_unsupported()}
    pub(crate) fn request_remote_host_breath(&mut self)->Result<(),String>{self.network.request_remote_host_breath()}
    pub(crate) fn guest_configured_equipment_opted(&self)->bool{self.network.configured_equipment_opted()}
    pub(crate) fn confirmed_configured_clock(&self)->Option<ConfiguredClock>{self.surface()?;self.network.confirmed_configured_clock()}
    pub(crate) fn guest_equipment_opted(&self)->bool{self.network.equipment_opted()}
    pub(crate) fn guest_equipment_unsupported(&self)->bool{self.network.equipment_unsupported()}
    pub(crate) fn guest_equipment_snapshot(&self)->Option<&EquipmentSnapshot>{self.surface()?;self.network.equipment_snapshot()}
    pub(crate) fn guest_equipment_pending(&self)->Option<EquipmentOrder>{self.surface()?;self.network.equipment_pending()}
    pub(crate) fn request_equipment_snapshot(&mut self)->Result<(),String>{self.network.request_equipment_snapshot()}
    pub(crate) fn request_equipment_order(&mut self,expected:GuestEquipment,kind:EquipmentOrderKind,index:usize)->Result<u64,String>{
        if self.guest_equipment_snapshot().is_none_or(|s|s.equipped!=expected){return Err("V9 equipment changed before shop order".into());}
        self.network.send_equipment_order(kind,index)
    }
    pub(crate) fn request_equipment_action(&mut self,expected:GuestEquipment,hint:ActionHint)->Result<Option<u64>,String>{
        if self.guest_equipment_snapshot().is_none_or(|s|s.equipped!=expected)||self.guest_equipment_pending().is_some(){return Ok(None);}
        self.network.send_equipment_action(hint).map(Some)
    }
    pub(crate) fn enable_industry_topology_v15(&mut self)->Result<(),String>{
        if !self.world.compact_frost||!self.world.extended.as_ref().is_some_and(|i|i.compact_network_storage()&&i.world_time_enabled()&&i.industry_topology_v15()){
            return Err("V15 requires actual immutable selected compact Extended Guest topology profile".into());
        }
        if self.world.extended.as_ref().is_some_and(|i|i.paged_ground_selected()&&!i.local_split_selected()){
            self.network.install_paged_ground_support(self.world.network)?;
        }
        if self.world.extended.as_ref().is_some_and(|i|i.hd_combined_network_terms().is_some()){
            self.network.install_hd_combined_topology_support(self.world.network,self.world.extended.as_ref().is_some_and(ExtendedProfileIdentity::topology_mutation_selected))
        }else{self.network.install_industry_topology_support(self.world.network)}
    }
    pub(crate) fn industry_topology_selected(&self)->bool{self.network.industry_topology_selected()}
    pub(crate) fn industry_topology_control_ready(&self)->bool{
        !self.industry_topology_selected()||self.surface().is_some()&&self.network.industry_topology_control_ready()
    }
    pub(crate) fn industry_topology_acknowledged(&self)->bool{
        self.world.extended.as_ref().is_some_and(ExtendedProfileIdentity::industry_topology_v15)
            &&self.surface().is_some()&&self.network.industry_topology_acknowledged()
    }
    pub(crate) fn hd_combined_topology_challenge(&self)->Option<(SessionBinding,crate::transport::HdCombinedTopologyChallenge)>{
        self.world.extended.as_ref()?.hd_combined_network_terms()?;self.surface()?;self.network.hd_combined_topology_challenge()
    }
    pub(crate) fn take_hd_combined_topology_offer(&mut self)->Option<crate::transport::HdCombinedTopologyOffer>{
        self.hd_combined_topology_challenge()?;self.network.take_hd_combined_topology_offer()
    }
    pub(crate) fn hd_combined_dynamic_current(&self)->Option<&crate::transport::HdCombinedDynamicFrame>{
        self.hd_combined_topology_challenge()?;self.surface()?;self.network.hd_combined_dynamic_current()
    }
    pub(crate) fn hd_combined_dynamic_acknowledged(&self)->bool{
        self.hd_combined_topology_challenge().is_some()&&self.network.hd_combined_dynamic_acknowledged()
    }
    pub(crate) fn ack_hd_combined_dynamic(&mut self,binding:SessionBinding,f:crate::transport::HdCombinedDynamicFrontier)->Result<bool,String>{
        if self.hd_combined_dynamic_current().is_none_or(|p|p.binding()!=binding||p.frontier()!=f){return Err("foreign actual combined Guest dynamic ACK".into());}
        self.network.ack_hd_combined_dynamic(binding,f)
    }
    pub(crate) fn hd_combined_topology_acknowledged(&self)->bool{
        self.hd_combined_topology_challenge().is_some()&&self.network.hd_combined_topology_acknowledged()
    }
    pub(crate) fn ack_hd_combined_topology(&mut self,binding:SessionBinding,c:crate::transport::HdCombinedTopologyChallenge)->Result<bool,String>{
        if self.hd_combined_topology_challenge()!=Some((binding,c))||self.surface().is_none(){return Err("foreign actual combined Guest ACK".into());}
        self.network.ack_hd_combined_topology(binding,c)
    }
    pub(crate) fn revoke_hd_combined_topology(&mut self)->Result<bool,String>{
        if self.world.extended.as_ref().is_none_or(|i|i.hd_combined_network_terms().is_none()){return Err("foreign selected combined Guest revoke".into());}
        self.network.revoke_hd_combined_topology()
    }
    pub(crate) fn paged_completed(&self)->Option<&crate::transport::global_paged_replica::PagedReplicaCompleted>{self.network.paged_completed()}
    pub(crate) fn take_paged_aux(&mut self)->Option<Vec<u8>>{self.network.take_paged_aux()}
    pub(crate) fn send_paged_aux(&self,bytes:&[u8])->Result<bool,String>{self.network.send_paged_aux(bytes)}
    pub(crate) fn release_paged_aux(&mut self,ground:crate::transport::global_paged_replica::PagedTransfer)->Result<(),String>{self.network.release_paged_aux(ground)}
    pub(crate) fn take_paged_object_delta(&mut self)->Option<Vec<u8>>{self.network.take_paged_object_delta()}
    pub(crate) fn take_paged_ground_delta(&mut self)->Option<(Arc<ReplicaDelta>,BeforeTiles,FrostSurface)>{self.network.take_paged_ground_delta()}
    pub(crate) fn hd_combined_guest_quiesce(&self)->Option<(SessionBinding,crate::transport::HdCombinedQuiesce,bool)>{
        self.world.extended.as_ref().filter(|i|i.topology_mutation_selected())?;self.network.hd_combined_guest_quiesce()
    }
    pub(crate) fn ack_hd_combined_guest_quiesce(&mut self,b:SessionBinding,q:crate::transport::HdCombinedQuiesce)->Result<bool,String>{
        if !self.world.extended.as_ref().is_some_and(ExtendedProfileIdentity::topology_mutation_selected){return Err("actual selected V23 Guest mutation profile missing".into());}
        self.network.ack_hd_combined_guest_quiesce(b,q)
    }
    pub(crate) fn take_industry_topology_offer(&mut self)->Option<crate::transport::IndustryTopologyOffer>{
        self.surface()?;self.network.take_industry_topology_offer()
    }
    pub(crate) fn industry_topology_challenge(&self)->Option<(SessionBinding,crate::transport::IndustryTopologyChallenge)>{
        self.surface()?;self.network.industry_topology_challenge()
    }
    pub(crate) fn ack_industry_topology(&mut self,binding:SessionBinding,c:crate::transport::IndustryTopologyChallenge)->Result<bool,String>{
        if self.surface().is_none(){return Err("V15 ACK requires current actual Guest Frost".into());}
        self.network.ack_industry_topology(binding,c)
    }
    pub(crate) fn revoke_industry_topology(&mut self)->Result<bool,String>{self.network.revoke_industry_topology()}
    pub(crate) fn enable_industry_view_v14(&mut self)->Result<(),String>{
        if !self.world.compact_frost||!self.world.extended.as_ref().is_some_and(|i|i.compact_network_storage()&&i.world_time_enabled()){
            return Err("V14 requires actual compact Extended Guest and canonical WorldTime".into());
        }
        self.network.install_industry_view_support(self.world.network)
    }
    pub(crate) fn industry_view_binding(&self)->Option<SessionBinding>{
        if !self.world.compact_frost||!self.world.extended.as_ref().is_some_and(|i|i.compact_network_storage()&&i.world_time_enabled()){
            return None;
        }
        self.surface()?;self.network.industry_view_binding()
    }
    pub(crate) fn request_industry_view(&mut self)->Result<bool,String>{
        if self.industry_view_binding().is_none(){return Ok(false);}
        self.network.request_industry_view()
    }
    pub(crate) fn take_industry_view(&mut self)->Option<crate::transport::IndustryViewPacket>{
        self.industry_view_binding()?;self.network.take_industry_view()
    }
    pub(crate) fn request_story_snapshot(&mut self)->Result<bool,String>{
        if self.world.extended.is_none()&&!self.world.compact_frost{return Err("story transport requires selected extended or compact world".into());}
        self.network.request_story_snapshot()
    }
    pub(crate) fn take_story_snapshot(&mut self)->Option<(SessionBinding,u64,Vec<u8>)>{
        if self.world.extended.is_none()&&!self.world.compact_frost{return None;}
        self.network.take_story_snapshot()
    }
    pub(crate) fn story_binding(&self)->Option<SessionBinding>{
        if self.world.extended.is_none()&&!self.world.compact_frost{return None;}
        self.surface()?;self.network.story_binding()
    }
    pub(crate) fn enable_world_time_replication(&mut self) -> Result<(), String> {
        self.network.enable_world_time_replication()
    }
    pub(crate) fn confirmed_world_time(&self) -> Option<crate::global_world_time::WorldTimeSnapshot> {
        self.surface()?;
        self.network.confirmed_world_time()
    }
    pub fn enable_object_replication(&mut self) -> Result<(), String> {
        self.network.enable_object_replication()
    }
    pub fn object_replication_enabled(&self) -> bool {
        self.network.object_replication_enabled()
    }
    pub fn object_received_frontier(&self) -> Option<(u64, u64)> {
        self.network.object_received_frontier()
    }
    pub fn enable_pose_replication(&mut self) -> Result<(), String> {
        self.network.enable_pose_replication()
    }
    pub fn pose_replication_enabled(&self) -> bool {
        self.network.pose_replication_enabled()
    }
    pub(crate) fn fleet_pose_capability(&self)->bool{self.network.fleet_pose_capability()}
    /// Only actual current authenticated v6 read, also wait for matching
    /// applied canonical frost and current confirmed world-time frontier.
    /// Read-only vehicle presentation is never a guest wallet or physics.
    pub(crate) fn confirmed_fleet_pose(&self)->Option<&FleetPoseFrame>{
        self.surface()?;
        let pose=self.network.confirmed_fleet_pose()?;
        (self.sequence()? >= pose.source_sequence
            && self.network.confirmed_world_time()?.confirmed_frame >= pose.confirmed_frame).then_some(pose)
    }
    pub(crate) fn confirmed_guest_foot_pose(&self)->Option<&BodyPose>{
        if self.fleet_pose_capability(){Some(&self.confirmed_fleet_pose()?.guest)}
        else{Some(&self.confirmed_pose()?.guest)}
    }
    pub(crate) fn confirmed_host_foot_pose(&self)->Option<&BodyPose>{
        if self.fleet_pose_capability(){match &self.confirmed_fleet_pose()?.host{
            HostPresence::Foot(body)=>Some(body),HostPresence::Driver{..}=>None,
        }}else{Some(&self.confirmed_pose()?.host)}
    }
    pub(crate) fn confirmed_pose_sequence(&self)->Option<u64>{
        if self.fleet_pose_capability(){Some(self.confirmed_fleet_pose()?.sequence)}else{Some(self.confirmed_pose()?.sequence)}
    }
    pub fn confirmed_pose(&self) -> Option<&HostPoseSnapshot> {
        if self.fleet_pose_capability(){return None;}
        self.surface()?;
        self.network.confirmed_pose().filter(|p| {
            body_pose_world_ok(&self.world, &p.host) && body_pose_world_ok(&self.world, &p.guest)
        })
    }
    pub fn poll(&mut self) -> GuestFrameResult {
        let before = (self.session(), self.sequence());
        let mut events = self.network.poll();
        if self.network.binding().is_some()
            && self
                .network
                .surface()
                .is_some_and(|f| !self.world.surface_ok(f))
        {
            self.network.disconnect();
            events.push(GuestEvent::Error("foreign global coop frost mask".into()));
        }
        if self.network.confirmed_pose().is_some_and(|p| {
            !body_pose_world_ok(&self.world, &p.host) || !body_pose_world_ok(&self.world, &p.guest)
        }) {
            self.network.disconnect();
            events.push(GuestEvent::Error("foreign global coop pose radius".into()));
        }
        if self.network.binding().is_none() {
            events.retain(|e| !matches!(e, GuestEvent::ObjectPacket { .. }|GuestEvent::ActionDecision{..}|GuestEvent::EquipmentShop{..}|GuestEvent::EquipmentAction{..}|GuestEvent::ConfiguredLifecycle{..}|GuestEvent::RemoteHostBreath{..}|GuestEvent::RemoteHostTools{..}));
        }
        let after = (self.session(), self.sequence());
        let frost_update = guest_frost_update(before, after, &events);
        GuestFrameResult {
            frost_update,
            refresh_visible_frost: before != after
                || events
                    .iter()
                    .any(|e| matches!(e, GuestEvent::Recovered { .. })),
            events,
        }
    }
    /// Submit only the direction hint from the guest's *read-only* replica and
    /// actual local ray. Caller triggers configured local presentation cadence,
    /// never a per-render-frame flood. Host checks independent real aim, reach,
    /// equipment, cadence and frost; no client scalar area/radius is sent.
    pub fn request_visible_heat(
        &mut self,
        terrain: &ForestTerrain,
        view: HostView,
        display_reach_m: f64,
    ) -> Result<Option<u64>, String> {
        let direction = self
            .surface()
            .and_then(|f| resolve_contact(&self.world, terrain, f, view, display_reach_m))
            .map(|hit| hit.direction);
        direction.map(|hint| self.send_heat_hint(hint)).transpose()
    }
    /// Explicit untrusted aim hint only, useful for the actual input transport
    /// and negative tests; host must never treat this as the trusted camera.
    pub fn send_heat_hint(&mut self, hint: DVec3) -> Result<u64, String> {
        if self.surface().is_none() {
            return Err("global coop guest has no current trusted replica".into());
        }
        self.network.send_heat(hint)
    }
    /// Existing GuestHeatIntent, for the actual guest-presented first scene
    /// contact (ground OR object). It carries ONLY a radial direction hint;
    /// host resolves its own current authenticated camera/geometry/tool. No
    /// guest object ID, budget, pose, radius or mark authority.
    pub fn request_routed_heat_hint(&mut self, direction: DVec3) -> Result<Option<u64>, String> {
        if self.surface().is_none() {
            return Ok(None);
        }
        if !direction.is_finite() || (direction.length_squared() - 1.).abs() > 1e-6 {
            return Err("invalid routed heat display hint".into());
        }
        self.network.send_heat(direction).map(Some)
    }
    pub fn retry_last_heat(&self) -> Result<(), String> {
        self.network.retry_last_heat()
    }
    /// Sends only bounded controls; the host derives simulation time and pose.
    pub fn send_movement(&mut self, input: MovementInput) -> Result<u64, String> {
        self.network.send_movement(GuestMovementIntent {
            sequence: 0,
            forward: input.forward,
            right: input.right,
            sprint: input.sprint,
            crouch: input.crouch,
            jump_pressed: input.jump_pressed,
            yaw_rad: input.yaw_rad,
            pitch_rad: input.pitch_rad,
        })
    }
    pub fn retry_last_movement(&self) -> Result<(), String> {
        self.network.retry_last_movement()
    }
    pub fn request_resume(&mut self) -> Result<(), String> {
        self.network.request_resume()
    }
}


#[cfg(test)]
mod combined_generator_identity_regressions{
    use super::*;
    #[test]
    fn generator_v19_rebinds_exact_fleet_and_separates_v17_even_before_first_purchase(){
        let inputs=FrozenFleetWireInputs::new(2000.,FleetTier::ALL.map(|tier|FrozenTierTerms{
            tier,travel_speed_m_s:20.,max_altitude_m:4.,capacity_kwh:0.,width_m:2.,aim_m:5.,
            can_heat:matches!(tier,FleetTier::Unimog|FleetTier::Hovercraft|FleetTier::Ufo),
            front_fan_m:1.,front_lead_m:0.,front_z_m:0.,aux_y_m:0.,aux_z_m:0.,cessna_flight:None,
        }));
        let base=ExtendedProfileIdentity{base:2,digest:3,world_time:true,configured_heat:true,research:true,industry:true,
            compact_snapshot_version:1,requires_compact_frost:true,fleet_limits:Some(inputs.rebound(3).unwrap()),
            fleet_wire_inputs:Some(inputs),normal_scene:false,compact_solo_storage:false,compact_network_storage:true,
            jetpack_solo:false,industry_topology_v15:false,hd_network_scene:None,paged_ground:false};
        let (scene,plan,station,pack)=(&b"scene"[..],&b"plan"[..],&b"station"[..],&b"pack"[..]);
        let old=base.clone().with_hd_combined_network_v17(scene,plan,5,station,pack).unwrap();
        let mut old_bytes=b"ExplicitCompactExtendedHdCombinedNetworkV17\0".to_vec();
        old_bytes.extend(crate::transport::INDUSTRY_TOPOLOGY_WIRE_VERSION.to_le_bytes());
        for block in [scene,plan,station,pack]{old_bytes.extend((block.len() as u32).to_le_bytes());old_bytes.extend(block);}
        old_bytes.extend(5u64.to_le_bytes());
        let expected=old_bytes.into_iter().fold(3u64,|h,b|(h^u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3));
        assert_eq!(old.fingerprint(),expected);
        assert!(old.hd_combined_generator_network_terms().is_none());
        let new=base.clone().with_hd_combined_network_v19(scene,plan,5,station,pack,b"pinned-generator").unwrap();
        assert_ne!(old.fingerprint(),new.fingerprint());
        assert_eq!(new.hd_combined_network_terms(),old.hd_combined_network_terms());
        assert_eq!(new.hd_combined_generator_network_terms(),Some(&b"pinned-generator"[..]));
        assert_eq!(new.fleet_limits.as_ref().unwrap().profile_id(),new.fingerprint());
        assert!(new.valid_hd_network_scene());
        let changed=base.clone().with_hd_combined_network_v19(scene,plan,5,station,pack,b"changed-generator").unwrap();
        assert_ne!(new.fingerprint(),changed.fingerprint());
        assert!(base.with_hd_combined_network_v19(scene,plan,5,station,pack,b"").is_err());
        let local=new.clone().with_local_split().unwrap();
        assert!(local.local_split_selected()&&!new.local_split_selected());
        assert_ne!(local.fingerprint(),new.fingerprint());
        assert_eq!(local.fleet_limits.as_ref().unwrap().profile_id(),local.fingerprint());
        assert_eq!(local.hd_combined_generator_network_terms(),new.hd_combined_generator_network_terms());
        assert!(old.with_local_split().is_err());
    }
}
