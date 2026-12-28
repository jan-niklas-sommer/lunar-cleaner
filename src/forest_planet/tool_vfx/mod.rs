//! Adapter for the E247 local example. Share runtime.rs with other entries.
//! The existing owner resolves the first visible surface and pays once.
pub(crate) mod review;
mod runtime;

pub(crate) use runtime::melt_mesh;
pub use runtime::{Aim, MeltBudget};
use runtime::{IDS, Present, Sample, Stage, ToolPresentation, ToolView, strokes::Extra};

use crate::{
    Control, Patch, Player, PreviewAssetRoot, preview_economy::ForestEconomy,
    preview_shop::ShopState,
};
use bevy::prelude::*;

pub struct ToolVfx;
impl Plugin for ToolVfx {
    fn build(&self, app: &mut App) {
        let unrelated_proof = std::env::var_os("FOREST_PROOF").is_some()
            && std::env::var_os("FOREST_TOOL_REVIEW").is_none()
            && std::env::var_os("FOREST_TOOL_VFX").is_none();
        review::install(app);
        if unrelated_proof {
            app.insert_resource(MeltBudget(32)); // original E247 contact budget
            return;
        }
        let root = app.world().resource::<PreviewAssetRoot>().0.clone();
        app.add_plugins(ToolPresentation(root))
            .add_systems(PostStartup, close_view)
            .add_systems(Update, observe.after(crate::sound).before(Present));
        if app.world().contains_resource::<review::Review>() {
            app.add_systems(
                Update,
                review::samples
                    .after(Stage::Animate)
                    .before(Stage::Mount)
                    .in_set(Present),
            );
            if app.world().contains_resource::<Extra>()
                && std::env::var("FOREST_TOOL_REVIEW").as_deref() == Ok("depth")
            {
                app.add_systems(
                    Update,
                    review::depth
                        .after(Stage::Mount)
                        .before(Stage::Paint)
                        .in_set(Present),
                );
            }
        }
    }
}

// While crouched the closest original glove surfaces reach inside the
// standard 10 cm near plane. Keep one world view and its depth buffer.
fn close_view(mut view: Single<&mut Projection, With<Player>>) {
    if let Projection::Perspective(lens) = &mut **view {
        lens.near = 0.04;
        lens.near_clip_plane.w = -lens.near;
    }
}

fn observe(
    state: Res<Control>,
    shop: Res<ShopState>,
    patch: Res<Patch>,
    economy: Res<ForestEconomy>,
    player: Single<&Transform, With<Player>>,
    mut view: ResMut<ToolView>,
) {
    let tool = economy.selected();
    let id = IDS[economy.selected_index()];
    debug_assert_eq!(id, tool.id);
    view.submit(Sample {
        id,
        aim: state.tool_aim,
        equipped: !shop.open && state.capture && tool.supported,
        eye: **player,
        pulse: state.tool_receipt,
        reach: tool.reach_m,
        width: tool.width_m,
        interval: tool.pulse_s,
        // Existing support, even when crouching between pulses. No raycast.
        clearance: player.translation.y
            - patch.support(player.translation.x, player.translation.z)
            - 0.15,
    });
    view.set_surface(state.tool_surface);
    view.set_trigger(state.use_cycle.trigger);
}
