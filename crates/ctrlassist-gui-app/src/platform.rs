//! What the driver asks of where it runs: a desktop, as the settings
//! window, or a browser, as the web service's page.
//!
//! The panes, their rows, the keys and what is asked of the daemon are
//! the same in both, and are the rest of this crate. What differs is
//! here, a file for each, with the same names in both: how a task is
//! run and a wait is waited, the clipboard, an icon by its names, a
//! link opened and a folder shown, the person's preferences and where
//! they are kept, and what is known of the machine only by being on
//! it. Each file's `run` is its entry point.

#[cfg(target_family = "wasm")]
mod browser;
#[cfg(not(target_family = "wasm"))]
mod desktop;

#[cfg(target_family = "wasm")]
pub use browser::run;
#[cfg(target_family = "wasm")]
pub(crate) use browser::*;
#[cfg(not(target_family = "wasm"))]
pub(crate) use desktop::*;
#[cfg(not(target_family = "wasm"))]
pub use desktop::{bind_catalog, run};

/// Which form of an icon is wanted first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IconForm {
    /// The monochrome `-symbolic` form, for a glyph the window tints.
    Symbolic,
    /// The colored form, for an icon whose color is the point.
    Color,
}

/// An icon as it was found.
pub(crate) struct IconFile {
    /// The icon, loaded.
    pub(crate) image: slint::Image,
    /// Its text, where it is an SVG: for a part of it to be given
    /// another color before it is loaded.
    pub(crate) svg: Option<String>,
}
