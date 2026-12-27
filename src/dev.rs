//! Only explicit debug + dev builds include the E115/E195 local tools.
mod console;
mod replay;
pub(crate) fn install(app: &mut bevy::prelude::App) {
    console::install(app);
    replay::install(app);
}
