//! E265/E271 one shared native world/session presentation registration and
//! typed future approved product source prerequisites. The candidate actually
//! uses world_source and install_fieldbook_session; no approved product role
//! constructor, second App, active mode or release is installed here.
use super::*;
use crate::global_vegetation_icicles::owner_tree_bank::hd_fleet_model_bank::VerifiedHdFleetModelBank;
use crate::global_extended_checkpoint::robot_contact_plane::VerifiedRobotTrackSource;
use crate::product_startup::{ProductStartup,ProductRole,ProductRoleProfiles,ProductPreferences};
use crate::forest_product_entry::NativeProductLaunch;

#[derive(Clone)]
pub(super) struct NativeWorldSource{
    pub(super) terrain:Arc<ForestTerrain>,pub(super) layout:Arc<ForestLayout>,
    pub(super) home:layout::VillageAnchor,pub(super) endpoint:DVec3,pub(super) start:DVec3,
}
/// Preserve the actual deterministic current native world seed, existing
/// layout settings, connected home road and ten-metre spawn. The historical
/// explicit swim/proof adapter may still change its own start downstream.
pub(super) fn world_source()->Result<NativeWorldSource,String>{
    let terrain=Arc::new(ForestTerrain::new(42,RADIUS)?);
    build_world_source(terrain, ForestLayoutSettings::default())
}
/// Selected Solo/Host new-world entry. The actual validated size is carried
/// by the immutable terrain sampler; existing save/coop/scene consumers can
/// recompute the proper selected recipe without a mutable global variable.
/// The established default/proof route is still separate and unchanged.
pub(super) fn world_source_for_size(
    profile:global_save_adapter::planet_size::PlanetSizeProfile, seed:u64,
)->Result<NativeWorldSource,String>{
    let terrain=Arc::new(profile.terrain(seed)?);
    match NATIVE_ASSET_ROOT.get(){
        Some(root)=>selected_world_at(terrain,profile,root),
        None=>build_world_source(terrain,profile.layout_settings()),
    }
}
fn selected_world_at(terrain:Arc<ForestTerrain>,profile:global_save_adapter::planet_size::PlanetSizeProfile,root:&Path)->Result<NativeWorldSource,String>{
    if super::architecture_candidate_enabled() && terrain.seed()==crate::worldpack::ATLAS_SEED &&
        profile.version()==global_save_adapter::planet_size::CURATED_PLANET_SIZE_PROFILE_VERSION{
        let loaded=(|| -> Result<Option<NativeWorldSource>,String>{
            let Some(mut verified)=crate::worldpack::release::load_plan(root,&terrain,profile)? else{return Ok(None);};
            let layout=verified.layout.take().ok_or("verified cooked source missing layout")?;
            let mut world=finish_world_source(terrain.clone(),Arc::new(layout))?;
            verified.install(&world.terrain,Arc::get_mut(&mut world.layout).ok_or("unexpected shared cooked layout")?,world.start,
                |t,l|Ok(global_save_adapter::global_save_profile(t,l,SNOW_M)?.identity().layout.recipe_digest))?;
            Ok(Some(world))
        })();
        match loaded{Ok(Some(world))=>{install_cooked_callbacks();return Ok(world);},Ok(None)=>{},Err(e)=>eprintln!("Curated worldpack rejected; using original generator: {e}")}
    }
    build_world_source(terrain,profile.layout_settings())
}
fn build_world_source(terrain:Arc<ForestTerrain>,settings:ForestLayoutSettings)->Result<NativeWorldSource,String>{
    let layout=Arc::new(ForestLayout::new(&terrain,settings)?);
    finish_world_source(terrain,layout)
}
pub(super) fn place_world_station(layout:&mut ForestLayout,t:&ForestTerrain,start:DVec3)->Result<preview_world_support::NormalHomebasePlan,String>{
    if super::architecture_candidate_enabled(){
        if let Some(p)=crate::worldpack::release::apply_installed_station(layout,t,start){return Ok(p);}
    }
    preview_world_support::NormalHomebasePlan::place_and_reserve(layout,t,start)
}
fn install_cooked_callbacks(){
    crate::preview_world_placements::VillageLayoutV2::install_cooked(crate::worldpack::release::cached_village);
    crate::preview_global_layout::install_cooked_vegetation(crate::worldpack::release::cached_vegetation);
}
fn finish_world_source(terrain:Arc<ForestTerrain>,layout:Arc<ForestLayout>)->Result<NativeWorldSource,String>{
    let home=*layout.villages().iter().find(|v|v.is_homebase).ok_or("actual home anchor missing")?;
    let endpoint=layout.roads().iter().find_map(|r|{
        if r.from==home.node{Some(r.end)}else if r.to==home.node{Some(r.start)}else{None}
    }).ok_or("actual home-connected road missing")?;
    let heading=tangent(endpoint,home.direction);
    let start=if terrain.selected_planet_recipe().is_some(){
        let angle=10.0/terrain.radius_m();
        (home.direction*angle.cos()+tangent(heading,home.direction)*angle.sin()).normalize()
    }else{step_dir(home.direction,heading,10.)};
    Ok(NativeWorldSource{terrain,layout,home,endpoint,start})
}

/// One future approved setup before a real role is chosen. These are the
/// actual immutable original tokens, moved to existing owners/presenters
/// when the eventual typed product entry exists (no duplicate verification,
/// world, wallet, network, garage, checkpoint or second App here).
/// In particular the V17 matching frozen core source is not proof of actual
/// V17 native role/peer release; approval must stay absent until that real
/// complete shared product path and E250/E271 are accepted.
pub(super) struct NativeProductSources{
    pub(super) startup:ProductStartup,pub(super) roles:ProductRoleProfiles,pub(super) launch:NativeProductLaunch,
    pub(super) world:NativeWorldSource,pub(super) plan:preview_world_support::NormalHomebasePlan,
    pub(super) heading:DVec3,pub(super) frame:LocalFrame,
    pub(super) tree_bank:VerifiedOwnerTreeBank,pub(super) fleet_bank:VerifiedHdFleetModelBank,
    pub(super) tracks:VerifiedRobotTrackSource,
    pub(super) generator:global_supply::gas_generator::FrozenGasGeneratorTerms,
}
impl NativeProductSources{
    pub(super) fn prepare()->Result<Self,String>{
        // Never bootstrap a guessed Medium world or a default Solo role.
        // This historical dormant shortcut is unavailable even when approval
        // is later present; the actual typed Cozy selection is required.
        let _=ProductStartup::prepare()?;
        Err("typed product role and size selection required".into())
    }
    pub(super) fn prepare_selected(startup:ProductStartup,launch:NativeProductLaunch)->Result<Self,String>{
        let roles=startup.role_profiles();
        roles.check_owner_codec(ProductRole::Solo,global_extended_checkpoint::PAGED_EXTENDED_SOLO_EXTENSION)?;
        roles.check_owner_codec(ProductRole::Host,global_extended_checkpoint::PAGED_EXTENDED_HOST_EXTENSION)?;
        let root=startup.asset_inputs().root();
        let tree_bank=VerifiedOwnerTreeBank::verify_selected(root,true,true)?.ok_or("actual approved HD original tree bank missing")?;
        startup.asset_inputs().check_hd_bank_read(tree_bank.verified_root(),tree_bank.profile_tag())?;
        let fleet_bank=VerifiedHdFleetModelBank::verify(root)?;
        let tracks=VerifiedRobotTrackSource::verify(root)?;
        if !fleet_bank.matches_root(root)||!tracks.matches_root(root)||!tracks.current(){return Err("actual original product bank root changed".into());}
        let track_terms=tracks.profile().frozen_bytes()?;
        let generator=global_extended_checkpoint::load_verified_generator_terms(root)?;
        roles.check_generator_terms(&generator.frozen_identity_bytes()?)?;
        roles.check_original_models(tree_bank.profile_tag().ok_or("actual tree profile unavailable")?,
            fleet_bank.profile_tag().ok_or("actual Fleet profile unavailable")?,&track_terms)?;
        let size=startup.size_profile();
        let seed=startup.seed();
        roles.check_world_selection(size,seed)?;
        if !crate::fleet_profiles::FleetProfiles::load_for_global(root,size.face_resolution())?.energy_free_players(){
            return Err("actual approved product requires E288 robot-only power source".into());
        }
        // Future approved product uses the same actual typed source as the
        // candidate. Approval remains absent; no legacy-size substitution.
        let mut world=selected_world_at(Arc::new(size.terrain(seed)?),size,root)?;
        // Reserve the one verified construction plot before computing the
        // canonical profile or lending the layout to any runtime consumer.
        let plan=place_world_station(
            Arc::get_mut(&mut world.layout).ok_or("new product layout shared before Homebase selection")?,
            &world.terrain,world.start)?;
        let actual=global_save_adapter::global_save_profile(&world.terrain,&world.layout,SNOW_M)?;
        // Pre-world Guest hint is compared against actual rebuilt layout,
        // frozen size/seed and independent approved Host fingerprint before
        // any native App/owner is installed; the actual handshake still owns
        // the authority. Local selected slots are rechecked here as well.
        launch.verify_world(&startup,&actual)?;
        let heading=tangent(plan.base().frame.origin.normalize(),world.start);
        let first=crate::worldpack::release::cached_sample(&world.terrain,world.start).map(|s|s.ground_position()).or_else(||world.terrain.ground_position(world.start)).ok_or("actual product spawn ground missing")?;
        let frame=LocalFrame::from_radial(first,world.start)?;
        // Same previously shared lazy movement/asset root; do this only
        // after actual approval, bank/role and world-source validation.
        if bind_native_asset_root(root)?!=root{return Err("actual product runtime asset root differs".into());}
        Ok(Self{startup,roles,launch,world,plan,heading,frame,tree_bank,fleet_bank,tracks,generator})
    }
}

/// Only the opaque approved product preferences/verified bank path below
/// installs this presentation tag. It has no authority or gameplay state.
#[derive(Resource)]
pub(super) struct ApprovedProductPresentation;
pub(super) enum FieldbookPreferences{
    Candidate,
    Product{files:ProductPreferences,fleet_bank:VerifiedHdFleetModelBank},
}
/// The already existing native consumer registration. Current dev Fieldbook
/// actually calls this with Candidate; the typed future product preferences
/// wrapper can share it only AFTER the genuine typed product controller and
/// its verified selected banks have been installed. Do not equate V16's
/// on-foot controller with that full product; no product role is created or
/// promoted here. Same existing registration order and one frame finalizer.
pub(super) fn install_fieldbook_session(app:&mut App,root:PathBuf,start:DVec3,heading:DVec3,seed:u64,
    weather_assets:bool,preferences:FieldbookPreferences)->Result<(),String>{
    let (jetpack,fleet,hd_network,station,industry,combined_v17)={let book=app.world().get_resource::<native_book::NativeBookController>()
        .ok_or("actual selected fieldbook controller missing")?;
        (book.jetpack_enabled(),book.extended_enabled()&&(!book.hd_network_enabled()||book.hd_combined_v17_enabled()),book.hd_network_enabled(),
            book.normal_station_enabled(),book.industry_enabled(),book.hd_combined_v17_enabled())};
    let (product_language,product_fleet_bank)=match preferences{
        FieldbookPreferences::Candidate=>{native_audio::install(app,root.clone(),true);(None,None)},
        FieldbookPreferences::Product{files,fleet_bank}=>{
            // Never install a partial current V16 on-foot presentation as
            // the future full package; a real multi-role product controller
            // and its actual role release integration are still required.
            if !jetpack||!fleet||!station||!industry||!fleet_bank.matches_root(&root){
                return Err("actual full product fieldbook presentation selection unavailable".into());}
            native_audio::install_product(app,root.clone(),files.audio)?;
            app.insert_resource(ApprovedProductPresentation);
            (Some(files.language),Some(fleet_bank))
        },
    };
    native_visuals::install(app,root.clone(),seed,weather_assets);
    native_configured_fx::install(app,root.clone());
    native_story::install(app);
    if let Some(file)=product_language{native_book::install_product(app,file)?;}else{native_book::install(app);}
    if combined_v17||product_fleet_bank.is_some(){native_jetpack::install_combined(app,root.clone())?;}else if jetpack{native_jetpack::install(app,root.clone());}
    if fleet{
        native_fleet::install(app,&root,start,heading,active_world_face_resolution()).map_err(|e|format!("actual unified fleet presentation/catalog: {e}"))?;
        let robot_source=app.world_mut().resource_mut::<native_book::NativeBookController>().take_robot_track_source()?;
        if product_fleet_bank.is_some()&&robot_source.is_none(){return Err("actual original product robot tracks missing".into());}
        if station{
            if let Some(bank)=product_fleet_bank{native_fleet::install_hd_originals_verified(app,&root,bank)?;}
            else{native_fleet::install_hd_originals(app,&root)?;}
        }
        match robot_source{
            Some(source)=>native_industry_runtime::install_with_robot_tracks(app,industry,Some((root.as_path(),source))),
            None=>native_industry_runtime::install(app,industry),
        }?;
        app.add_systems(Update,finish_native_extended_frame.after(native_industry_runtime::dispatch).after(native_fleet::dispatch_confirmed).before(GlobalStreamingRenderSet));
    }else if hd_network{
        // Selected actual on-foot HD candidate has no dormant Fleet/industry.
        // Its one actual timed Extended Host still needs the exact finalizer.
        app.add_systems(Update,finish_native_extended_frame.after(native_session_dispatch).before(GlobalStreamingRenderSet));
    }
    Ok(())
}
