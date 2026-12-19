//! Compiles the filter for the kernel's own machine, which takes a clang
//! that can: `CTRLASSIST_BPF_CLANG`, or the one on the path. The result is
//! the same whatever machine it is built on or for.

use std::error::Error;
use std::path::PathBuf;
use std::process::Command;

fn main() -> Result<(), Box<dyn Error>> {
    let clang = std::env::var_os("CTRLASSIST_BPF_CLANG").unwrap_or_else(|| "clang".into());
    println!("cargo::rerun-if-env-changed=CTRLASSIST_BPF_CLANG");
    println!("cargo::rerun-if-changed=src/filter.bpf.c");
    let out = std::env::var_os("OUT_DIR").ok_or("cargo sets OUT_DIR for a build script")?;
    let built = Command::new(&clang)
        // The debug information is what the kernel's types are found by.
        .args(["-target", "bpf", "-O2", "-g", "-Wall", "-Werror"])
        // No trace of where it was built.
        .args(["-fdebug-compilation-dir=.", "-c", "src/filter.bpf.c", "-o"])
        .arg(PathBuf::from(out).join("filter.bpf.o"))
        .status()
        .map_err(|error| {
            format!("{clang:?} can't be run: {error}. The microphone's filter is built by clang; CTRLASSIST_BPF_CLANG can name one")
        })?;
    if !built.success() {
        return Err(format!("{clang:?} couldn't build the microphone's filter: {built}").into());
    }
    Ok(())
}
