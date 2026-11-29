use nu_plugin::{MsgPackSerializer, serve_plugin};
use nu_plugin_gpui::{GpuiPlugin, runtime, ui};

/// GPUI has to own the main thread, so the plugin is served from a second
/// thread. When Nushell closes the plugin (shell exit or plugin GC), that
/// thread ends the process, which also closes the GUI app.
fn main() {
    let (tx, rx) = futures::channel::mpsc::unbounded();
    runtime::install_ui_channel(tx);
    std::thread::spawn(|| {
        serve_plugin(&GpuiPlugin, MsgPackSerializer);
        std::process::exit(0);
    });
    ui::run(rx);
}
