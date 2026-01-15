use nu_plugin::{Plugin, PluginCommand};

mod commands;

pub use commands::*;

/// The Fortichels plugin provides an enhanced `ls` command with file sequence packing
/// for VFX and animation workflows.
pub struct FortichelsPlugin;

impl Plugin for FortichelsPlugin {
    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").into()
    }

    fn commands(&self) -> Vec<Box<dyn PluginCommand<Plugin = Self>>> {
        vec![Box::new(Ls)]
    }
}
