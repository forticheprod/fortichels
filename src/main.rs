use nu_plugin::{MsgPackSerializer, serve_plugin};
use nu_plugin_fls::FortichelsPlugin;

fn main() {
    // Serve the Fortichels plugin using MsgPack serialization.
    // This plugin provides the `fls` command which lists files
    // with VFX/animation sequence packing support.
    serve_plugin(&FortichelsPlugin, MsgPackSerializer {})
}
