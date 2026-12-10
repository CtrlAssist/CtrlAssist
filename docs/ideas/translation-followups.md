# Translation follow-ups

What was left when the tray's text went through gettext beside the window's. How both are wired, and why, is in [i18n.md](../i18n.md); how the tray's catalogs reach the packages is in [packaging/README.md](../../packaging/README.md#translations). No language is translated yet, and most of these wait for the first one.

- **The window's installed catalogs.** The window still binds its source tree's `lang/`, as it was at compile time, and nothing compiles its `.po` files. A first language therefore reaches the installed tray and not the installed window. It needs the tray's work again for Slint's side: a `msgfmt` step (or Slint's bundled translations for `@tr()`), and a directory the installed binary binds, which the tray's rule (`share/locale` under the binary's prefix) would serve.
- **A merge recipe.** Nothing merges a refreshed template into a `.po` file: with the first, a recipe that runs `msgmerge` over each, and `i18n-check` widened to fail on a `.po` behind its template.
- **A check of the installed catalogs.** `just package-test` and the virtual machine checks have no file to look for while the tree holds no language. With the first `.po`, each gains a look for its `.mo` under `share/locale`, and the `daemon` check a tray started in that language.
- **`i18n-check` in CI.** The hook runs locally only: the runner's xgettext can't read Rust, and it has no `slint-tr-extractor`. A step under the flake's shell would have both, at the cost of a dev shell in a job, for a check the hook runs before each commit. CI does catch a tray message missing from its template, through the tray's own test.
- **Plural forms.** The tray's lines with a count in them are plain messages: `{0} of {1} pads connected` and `Pads ({0}/{1} connected)` say "pads" whatever the count, and a held setup's sentence is one message for each case English tells apart (one virtual pad or several, one pad away or several). A language with more plural forms than English has no message for its others. `ngettext` would give it them, and takes an English singular beside each plural, which for the first two is a change of wording.
- **A list of names.** "A and B and C" is made by joining a name to the ones before it with `{0} and {1}`, and likewise `{0} or {1}`. A language that lists otherwise (a comma, then a last word) has no message to say so in.
- **Contexts for the short words.** `On`, `Off`, `Stop`, `Start` and `Forget` are each one message wherever they are shown. `pgettext` contexts would split a word by where it is used, which no language has asked for.
- **The daemon's words in the menu.** A profile's rows are the tray's message around a field's label and a choice's, which the daemon serves in English to the window and the tray alike. Translating them is a domain for the form's words that both read, or the labels becoming keys each client has messages for.
- **The made-up language on a panel.** `just i18n-pseudo-tray` writes what the tray shows as a page, which shows what isn't a message and not what a panel cuts short or wraps. A tray staged with that catalog (`just docs-tray-stage`, whose `i18n-compile` would have to leave the catalog in place) would show the rest.

**Would bring them in.** The first translation contributed, for the first three; a stale template or a clipped label reaching `main`, or a language the plain messages can't serve, for the rest.

## Not checked on a desktop or in CI

- **The tray started by its systemd user unit takes the session's language.** The unit sets no environment, so that rests on the desktop importing its own into the user's service manager. The tray logs the locale it took at startup, or that the one named isn't installed. It needs a look in a real session once a language exists.
- **The Flatpak's tray takes it too.** A language's catalog is in the app's `.Locale` extension, which is installed for the languages the machine's Flatpak is set to; whether the sandbox then has a locale glibc will read a catalog under hasn't been tried.
- **No tray has been run in another language on a panel:** a catalog was read through gettext by the tray's tests, and by the Nix package's binary nowhere.
- **The CI changes run only on GitHub:** gettext and the generated locale in the job that tests, for the tray's lookup test, and gettext in the jobs that build packages.
- **The runners' `msgfmt --check` is an older gettext** that may not know Rust's format strings, so a translation that drops a `{0}` is refused by the dev shell's `i18n-compile` and by the Nix build, and perhaps not by the runners'.
