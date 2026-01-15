use nu_plugin::{MsgPackSerializer, serve_plugin};
use nu_plugin_fortichels::FortichelsPlugin;

fn main() {
    // Serve the Fortichels plugin using MsgPack serialization.
    // This plugin provides the `fortichels` command which lists files
    // with VFX/animation sequence packing support.
    serve_plugin(&FortichelsPlugin, MsgPackSerializer {})
}
