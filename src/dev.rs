//! Only explicit debug + dev builds include the E115 developer console.
mod console;
pub(crate) use console::install;
