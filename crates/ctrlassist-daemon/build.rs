//! Records where pkg-config says PipeWire's plugins are, the same answer
//! `pipewire-native`'s own build bakes in, so the daemon can check the one
//! that client can't start without is there before it would panic over it.
//! Without a pkg-config entry nothing is recorded, and the daemon looks in
//! the places distributions use alone.

fn main() {
    println!("cargo::rerun-if-env-changed=PKG_CONFIG_PATH");
    if let Ok(plugindir) = pkg_config::get_variable("libspa-0.2", "plugindir") {
        println!("cargo::rustc-env=CTRLASSIST_SPA_PLUGINDIR={plugindir}");
    }
}
