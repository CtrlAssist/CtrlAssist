//! The interface model's translations: its gettext domain, and the one
//! lookup every string it gives goes through. docs/i18n.md has the
//! layout and the workflow.

use std::cell::RefCell;
use std::collections::BTreeSet;
#[cfg(not(target_family = "wasm"))]
use std::io;
#[cfg(not(target_family = "wasm"))]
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
    if let Some(bracketed) = bracketed(msgid) {
        return bracketed;
    }
    translated(msgid)
}

/// What gettext has for `msgid`.
#[cfg(not(target_family = "wasm"))]
fn translated(msgid: &'static str) -> String {
    gettextrs::dgettext(DOMAIN, msgid)
}

/// A browser has no gettext: the message as it is written.
#[cfg(target_family = "wasm")]
fn translated(msgid: &'static str) -> String {
    msgid.to_string()
}

thread_local! {
    /// The messages asked for on this thread since
    /// [`collect_messages`], or `None` where nothing collects them.
    static ASKED: RefCell<Option<BTreeSet<&'static str>>> = const { RefCell::new(None) };
}

/// `msgid` between brackets, and remembered, while this thread collects
/// the messages asked for.
fn bracketed(msgid: &'static str) -> Option<String> {
    ASKED.with_borrow_mut(|asked| {
        asked.as_mut()?.insert(msgid);
        Some(format!("⟦{msgid}⟧"))
    })
}

/// Has this thread's lookups answer with each message between `⟦` and
/// `⟧`, and remembers them, until [`take_messages`]. For an interface's
/// test that every string it shows is a message of a template: what the
/// model says is then told from text that never went through gettext,
/// as the interface's own bracketed messages are.
pub fn collect_messages() {
    ASKED.set(Some(BTreeSet::new()));
}

/// Ends what [`collect_messages`] began, and gives the messages asked
/// for since; nothing where this thread wasn't collecting.
#[must_use]
pub fn take_messages() -> BTreeSet<&'static str> {
    ASKED.take().unwrap_or_default()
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
#[cfg(not(target_family = "wasm"))]
pub fn bind_catalogs(directory: &Path) -> io::Result<()> {
    gettextrs::bindtextdomain(DOMAIN, directory)?;
    // The catalogs' text arrives as UTF-8 whatever the locale's own
    // encoding, which is what a Rust string holds.
    gettextrs::bind_textdomain_codeset(DOMAIN, "UTF-8")?;
    Ok(())
}
