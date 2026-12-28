//! Compiles the settings window's own `.slint` files, from where the
//! window's crate keeps them.

fn main() {
    slint_build::compile_with_config(
        "../../../../crates/ctrlassist-gui/slint-project.json",
        slint_build::CompilerConfiguration::new(),
    )
    .expect("the window's Slint UI compiles, as it does for the window");
}
