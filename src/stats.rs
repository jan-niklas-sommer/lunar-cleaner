pub mod achievements;
pub mod production;

/// One native entry point, same existing production observer plus the
/// authority-gated achievement observer. No UI, Steam or save ownership here.
pub struct ProductionStatsPlugin;
impl bevy::prelude::Plugin for ProductionStatsPlugin {
    fn build(&self, app: &mut bevy::prelude::App) {
        app.add_plugins((
            production::ProductionStatsPlugin,
            achievements::AchievementPlugin,
        ));
    }
}
