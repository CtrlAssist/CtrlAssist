//! Tells the crate what it was built for, for the diagnostic bundle.

fn main() {
    println!(
        "cargo::rustc-env=CTRLASSIST_BUILD_TARGET={}",
        std::env::var("TARGET").expect("cargo sets TARGET for build scripts")
    );
}
