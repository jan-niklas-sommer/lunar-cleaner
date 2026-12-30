//! E271 typed pre-world product entry adapter; this module is used by the
//! existing Cozy selector before constructing the one native game App. No
//! development argv/env, arbitrary seed, second world or authority. Approval
//! is intentionally absent until the real release acceptance.
use super::*;
use crate::product_startup::{ProductBootstrap,ProductStartup,ProductOwnedRole,ProductStartChoice,ProductLocalBoot,ProductRole};

/// The ordinary selector's explicit request, not permission to change the
/// compiled world profile or to import a historical save. Guest selects a
/// concrete private invitation and network scope before any terrain sampling.
pub(super) enum ProductLaunchSelection{
    Solo{size:PlanetSize,choice:ProductStartChoice},
    Host{size:PlanetSize,choice:ProductStartChoice,address:SocketAddrV4,scope:preview_coop::TransportScope},
    Guest{path:PathBuf,scope:preview_coop::TransportScope},
}
/// One-use actual selected startup intent. It is not printable (Guest holds
/// the private parsed capability); no copy of owner, wallet or FrostSurface.
pub(super) enum NativeProductLaunch{
    Solo(ProductLocalBoot),
    Host{slot:ProductLocalBoot,address:SocketAddrV4,scope:preview_coop::TransportScope},
    Guest{hint:native_size_invite::SelectedJoinTicket,scope:preview_coop::TransportScope},
}
impl NativeProductLaunch{
    pub(super) fn role(&self)->SessionRole{match self{Self::Solo(_)=>SessionRole::Solo,Self::Host{..}=>SessionRole::Host,Self::Guest{..}=>SessionRole::Guest}}
    pub(super) fn verify_world(&self,startup:&ProductStartup,actual:&global_save_adapter::GlobalSaveProfile)->Result<(),String>{
        let size=actual.selected_size().ok_or("actual selected product geometry missing")?;
        let roles=startup.role_profiles();roles.check_world_selection(size,actual.identity().seed)?;
        if !actual.requires_compact_frost()||!size.matches_geometry(actual.identity().radius_m,actual.face_resolution()){
            return Err("actual selected product compact world geometry differs".into());
        }
        match self{
            Self::Solo(slot)=>{if slot.role()!=ProductOwnedRole::Solo{return Err("selected Solo role differs".into());}slot.revalidate(startup)?;},
            Self::Host{slot,address,scope}=>{if slot.role()!=ProductOwnedRole::Host{return Err("selected Host role differs".into());}scope.validate_bind(*address)?;slot.revalidate(startup)?;},
            Self::Guest{hint,scope}=>{
                let expected=replica::WorldIdentity{epoch:hint.claimed_world().epoch,profile:roles.expected_profile(ProductRole::Host)};
                let ticket=hint.verify_world(actual,expected)?;
                if ticket.scope()!=*scope{return Err("selected product Guest scope changed".into());}
                scope.validate_join(ticket.address)?;
            }
        }
        Ok(())
    }
}
/// Resolve the existing Cozy selector's current approved request *before*
/// native terrain generation. This does no network listen/connect, no role
/// creation, no checkpoint read, and no preference or save write.
pub(super) fn select(bootstrap:ProductBootstrap,selection:ProductLaunchSelection)->Result<(ProductStartup,NativeProductLaunch),String>{
    match selection{
        ProductLaunchSelection::Solo{size,choice}=>{
            let (startup,slot)=bootstrap.select_local(ProductOwnedRole::Solo,size,choice)?;
            Ok((startup,NativeProductLaunch::Solo(slot)))
        },
        ProductLaunchSelection::Host{size,choice,address,scope}=>{
            scope.validate_bind(address)?;
            let (startup,slot)=bootstrap.select_local(ProductOwnedRole::Host,size,choice)?;
            Ok((startup,NativeProductLaunch::Host{slot,address,scope}))
        },
        ProductLaunchSelection::Guest{path,scope}=>{
            let source=bootstrap.selected_join_source(&path)?;
            let hint=native_size_invite::read_product_prebootstrap_join_ticket(&source,scope,bootstrap.size_profiles())?;
            let startup=bootstrap.select_guest(&source,hint.size(),hint.seed(),hint.claimed_world().profile)?;
            Ok((startup,NativeProductLaunch::Guest{hint,scope}))
        }
    }
}
/// Actual selected entry: builds and verifies the one native source, then
/// runs the same existing app. Not called until the genuine typed pre-world
/// selector supplies a choice; no hardwired Medium or development fallback.
pub(super) fn run_selected(bootstrap:ProductBootstrap,selection:ProductLaunchSelection)->Result<AppExit,String>{
    let (startup,launch)=select(bootstrap,selection)?;
    let sources=native_product::NativeProductSources::prepare_selected(startup,launch)?;
    Ok(super::run_native(Some(sources)))
}
/// GUI-subsystem errors must remain visible even before an approved private
/// namespace exists; this is a native fatal diagnosis, not a second menu.
pub(super) fn report_startup_error(message:&str){crate::product_startup::report_startup_error(message);}
