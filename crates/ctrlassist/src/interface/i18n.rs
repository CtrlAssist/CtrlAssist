//! The interface model's translations: its gettext domain, and the one
//! lookup every string it gives goes through. docs/i18n.md has the
//! layout and the workflow.

use std::io;
use std::path::Path;

/// The interface model's gettext domain: the name of its template and
/// its catalogs.
pub const DOMAIN: &str = "ctrlassist-interface";

/// The model's text for `msgid`, in the language the process took from
/// its environment, or `msgid` itself where no catalog has it or the
/// process took none. The domain is named on every lookup, so the
/// process's default domain is left alone.
///
/// Only a string literal is a message: `just i18n-extract` reads the call
/// sites, and can't follow a constant or a computed string.
pub(crate) fn gettext(msgid: &'static str) -> String {
    gettextrs::dgettext(DOMAIN, msgid)
}

/// Binds the model's catalogs to `directory`, a `share/locale` such as
/// the one under a binary's prefix, and has their text arrive as UTF-8.
///
/// It takes no locale: that is the process's own to do, before it has a
/// second thread, and a process that doesn't is shown the source
/// strings.
///
/// # Errors
///
/// Fails if the directory or the encoding can't be bound.
pub fn bind_catalogs(directory: &Path) -> io::Result<()> {
    gettextrs::bindtextdomain(DOMAIN, directory)?;
    // The catalogs' text arrives as UTF-8 whatever the locale's own
    // encoding, which is what a Rust string holds.
    gettextrs::bind_textdomain_codeset(DOMAIN, "UTF-8")?;
    Ok(())
}
