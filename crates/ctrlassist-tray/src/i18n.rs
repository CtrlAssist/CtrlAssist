//! The tray's translations: its gettext domain, where its catalogs are
//! read from, and the one lookup every string it shows goes through.
//! docs/i18n.md has the layout and the workflow.

#![expect(
    unsafe_code,
    reason = "`setlocale`, which must run before any other thread exists"
)]

use std::io;
use std::path::{Path, PathBuf};

use gettextrs::LocaleCategory;

/// The tray's gettext domain: the name of its template and its catalogs.
const DOMAIN: &str = "ctrlassist-tray";

/// The tray's text for `msgid`, in the language [`init`] took from the
/// environment, or `msgid` itself where no catalog has it. The domain is
/// named on every lookup, so the process's default domain is left alone.
///
/// Only a string literal is a message: `just i18n-extract` reads the call
/// sites, and can't follow a constant or a computed string.
pub(crate) fn gettext(msgid: &'static str) -> String {
    #[cfg(test)]
    if let Some(bracketed) = tests::bracketed(msgid) {
        return bracketed;
    }
    gettextrs::dgettext(DOMAIN, msgid)
}

/// Takes the message language from the environment and binds the tray's
/// catalogs. Returns the locale taken, or `None` where the environment
/// names one that isn't installed: the tray's text is then the source
/// strings, as it is in the `C` locale, where gettext reads no catalog.
///
/// Only `LC_MESSAGES` is set, so nothing else in the process changes its
/// number or date handling. Tests never call this, which is why they see
/// the source strings whatever the developer's environment says.
///
/// # Errors
///
/// Fails if the catalogs' directory or their encoding can't be bound.
///
/// # Safety
///
/// No other thread may exist yet: `setlocale` changes the process's
/// locale and reads its environment without synchronization.
pub(crate) unsafe fn init() -> io::Result<Option<String>> {
    let catalogs = std::env::current_exe()
        .ok()
        .and_then(|exe| catalog_dir(&exe));
    // SAFETY: the caller's guarantee, which is this function's own.
    unsafe { start(catalogs.as_deref()) }
}

/// Where the catalogs of the binary at `exe` are: `<prefix>/share/locale`
/// for `<prefix>/bin/ctrlassist`. The rule is the binary's place alone,
/// with no fixed path beside it, so it is `/usr/share/locale` for a
/// package, the store path's own for Nix, `/app/share/locale` in the
/// Flatpak, and `target/share/locale` for a build tree's binary, where
/// `just i18n-compile` writes.
fn catalog_dir(exe: &Path) -> Option<PathBuf> {
    Some(exe.parent()?.parent()?.join("share/locale"))
}

/// [`init`] with the catalogs' directory given.
///
/// # Safety
///
/// As [`init`].
unsafe fn start(catalogs: Option<&Path>) -> io::Result<Option<String>> {
    // SAFETY: the caller's guarantee that no other thread exists.
    let locale = unsafe { gettextrs::setlocale(LocaleCategory::LcMessages, "") };
    if let Some(catalogs) = catalogs {
        gettextrs::bindtextdomain(DOMAIN, catalogs)?;
        // What the interface model says is in a domain of its own, whose
        // catalogs are installed beside the tray's.
        ctrlassist::interface::bind_catalogs(catalogs)?;
    }
    // The catalogs' text arrives as UTF-8 whatever the locale's own
    // encoding, which is what a Rust string holds.
    gettextrs::bind_textdomain_codeset(DOMAIN, "UTF-8")?;
    Ok(locale.map(|locale| String::from_utf8_lossy(&locale).into_owned()))
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeSet;
    use std::process::Command;

    use ctrlassist::form::Kind;
    use ctrlassist::{Audio, Hiding, Phase, Setup, SetupSink, SetupSource};
    use ksni::Tray as _;

    use super::*;
    use crate::menu::{self, Entry};
    use crate::notify::{NotificationSettings, Notifier};
    use crate::settings::{Failure, Step};
    use crate::state::tests::{profile, view, with_steam};
    use crate::state::{self, Toast, View};
    use crate::tray::{Action, PadTray};

    thread_local! {
        /// The messages asked for on this thread since a test began
        /// collecting them, or `None` where none has.
        static ASKED: RefCell<Option<BTreeSet<&'static str>>> = const { RefCell::new(None) };
    }

    /// `msgid` between brackets, and remembered, while this thread's test
    /// collects the messages asked for.
    pub(crate) fn bracketed(msgid: &'static str) -> Option<String> {
        ASKED.with_borrow_mut(|asked| {
            asked.as_mut()?.insert(msgid);
            Some(format!("⟦{msgid}⟧"))
        })
    }

    /// What the fixtures call their pads, profiles and parts, what their
    /// daemon says in its own words, and the brand: the only letters a
    /// shown text may hold outside a message. The longer of two that
    /// overlap comes first.
    const DATA: [&str; 20] = [
        "a virtual pad refused a write",
        "mode: no such preset",
        "/dev/input/event31",
        "address:dualsense",
        "Steam Controller",
        "address:8bitdo",
        "8BitDo Pro 2",
        "serial:xbox",
        "CtrlAssist",
        "DualSense",
        "Xbox pad",
        "Primary",
        "primary",
        "Virtual",
        "Generic",
        "default",
        "Assist",
        "assist",
        "broken",
        "couch",
    ];

    /// What of `text` is outside every message's brackets and isn't data.
    fn outside_messages(text: &str) -> String {
        let mut depth = 0_usize;
        let mut outside = String::new();
        for c in text.chars() {
            match c {
                '⟦' => depth += 1,
                '⟧' => depth -= 1,
                c if depth == 0 => outside.push(c),
                _ => {}
            }
        }
        DATA.iter()
            // And the fixture pads' tags, the ends of their ids, which a
            // pad's label carries after its name.
            .chain(&["desk", "share", "route", "bitdo", "sense", "xbox"])
            .fold(outside, |rest, data| rest.replace(data, ""))
    }

    /// `view` with every word the daemon serves for a preset's form made
    /// a number: a field's label, a choice's, a caption. They are the
    /// daemon's text and no message, and as numbers they can't hide a
    /// word of the tray's own that bypassed `gettext`.
    fn numbered(mut view: View) -> View {
        let mut number = 100_u32;
        let mut next = || {
            number += 1;
            number.to_string()
        };
        let ctrlassist::PresetForm::Served(fields) = &mut view.snapshot.preset_form else {
            return view;
        };
        for field in fields {
            field.label = next();
            if let Kind::Choice { choices } = &mut field.kind {
                for choice in choices {
                    choice.label = next();
                    if !choice.caption.is_empty() {
                        // One caption for a run of choices, as served.
                        choice.caption = "7".to_string();
                        choice.brief = next();
                    }
                }
            }
        }
        view
    }

    fn labels(entries: &[Entry], shown: &mut Vec<String>) {
        for entry in entries {
            match entry {
                Entry::Separator => {}
                Entry::Item { label, .. } => shown.push(label.clone()),
                Entry::Radio { choices, .. } => {
                    shown.extend(choices.iter().map(|choice| choice.label.clone()));
                }
                Entry::Sub { label, entries, .. } => {
                    shown.push(label.clone());
                    labels(entries, shown);
                }
            }
        }
    }

    /// Everything a tray that has taken `view` shows: title, tooltip
    /// and menu, the menu with Quit whatever the build.
    fn shown_by(view: View, heard: bool, shown: &mut Vec<String>) {
        let (actions, _clicked) = tokio::sync::mpsc::unbounded_channel();
        let mut tray = PadTray::new(actions);
        let reading = View {
            alive: true,
            ..View::default()
        };
        labels(
            &menu::whole(if heard { &view } else { &reading }, true),
            shown,
        );
        if heard {
            tray.hear();
        }
        tray.see(view);
        shown.push(tray.title());
        let tip = tray.tool_tip();
        shown.extend([tip.title, tip.description]);
    }

    fn said(news: impl IntoIterator<Item = Toast>, shown: &mut Vec<String>) {
        for toast in news {
            shown.extend([toast.summary, toast.body]);
        }
    }

    /// `couch` with as many pads as `present` has, each there or not,
    /// and as many virtual pads as `sinks`.
    fn of_pads(phase: Phase, present: &[bool], sinks: usize) -> View {
        let mut view = view(Some(phase), Hiding::Service);
        let pads = ["serial:xbox", "address:dualsense", "address:8bitdo"];
        let setup: &mut Setup = &mut view.snapshot.setups[0];
        setup.sources = present
            .iter()
            .zip(pads)
            .map(|(present, pad)| SetupSource {
                name: "assist".to_string(),
                pad: Some(pad.to_string()),
                present: *present,
                no_card: false,
            })
            .collect();
        setup.sinks = (0..sinks)
            .map(|_| SetupSink {
                battery: None,
                name: "virtual".to_string(),
                identity: "generic".to_string(),
                bluetooth: false,
                node: Some("/dev/input/event31".to_string()),
                speakers: Vec::new(),
                microphones: Vec::new(),
                haptics: Vec::new(),
            })
            .collect();
        view
    }

    /// The made-up language: with every message bracketed, nothing the
    /// tray shows has a letter outside the brackets but names, the
    /// daemon's own words and the brand, so no string bypasses `gettext`;
    /// and the messages asked for are the template's, so none is a
    /// string the extraction can't read and the template holds none that
    /// is never shown.
    #[test]
    #[expect(
        clippy::too_many_lines,
        reason = "one pass over every state the tray has words for"
    )]
    fn every_string_shown_is_a_message_in_the_template() {
        ASKED.set(Some(BTreeSet::new()));
        // What the interface model says for the tray is bracketed too,
        // and is a message of the model's template.
        ctrlassist::interface::collect_messages();
        let mut shown = Vec::new();

        // A daemon not heard of yet, away, another version, still read.
        shown_by(View::default(), false, &mut shown);
        shown_by(View::default(), true, &mut shown);
        let mut other = view(None, Hiding::Service);
        other.mismatch = Some("99.0.0".to_string());
        shown_by(other, true, &mut shown);
        let mut arriving = view(None, Hiding::Service);
        arriving.snapshot.hydrated = false;
        shown_by(arriving, true, &mut shown);
        // A profile that could start, by the pads it names.
        let mut ready = numbered(view(None, Hiding::Service));
        ready.snapshot.profiles[0].toml =
            "mode = \"toggle\"\nprimary = \"model:054c:0ce6\"\nassist = \"model:054c:0ce6\"\n"
                .to_string();
        shown_by(ready, true, &mut shown);

        // Each phase under each way of hiding, with a profile that isn't
        // set up, one that is wrong and one the daemon starts itself.
        let phases = [
            None,
            Some(Phase::Starting),
            Some(Phase::Running),
            Some(Phase::Held),
            Some(Phase::Failed),
        ];
        for (at, phase) in phases.into_iter().enumerate() {
            for hiding in [Hiding::Service, Hiding::Grab, Hiding::Looking] {
                let mut all = numbered(view(phase, hiding));
                all.snapshot.profiles.push(ctrlassist::Profile {
                    toml: ctrlassist_protocol::profile::DEFAULT_TOML.to_string(),
                    unset: vec!["primary".to_string(), "assist".to_string()],
                    ..profile("default", None)
                });
                all.snapshot
                    .profiles
                    .push(profile("broken", Some("no such preset")));
                all.snapshot.profiles[1].toml.push_str("managed = true\n");
                if let Some(daemon) = &mut all.snapshot.daemon {
                    daemon.realtime = at % 2 == 0;
                }
                shown_by(all, true, &mut shown);
            }
        }

        // A setup whose profile is gone: what it is made of, and its
        // line of the tooltip without a mode.
        for phase in [Phase::Starting, Phase::Running, Phase::Held, Phase::Failed] {
            let mut odd = view(Some(phase), Hiding::Service);
            odd.snapshot.profiles.clear();
            odd.snapshot.setups[0].reason = None;
            shown_by(odd.clone(), true, &mut shown);
            odd.snapshot.setups[0].sources[0].pad = None;
            odd.snapshot.setups[0].sinks[0].node = None;
            shown_by(odd, true, &mut shown);
        }

        // Pads away, remembered, and none.
        let mut away = numbered(view(Some(Phase::Held), Hiding::Service));
        away.snapshot.pads[1].connected = false;
        shown_by(away.clone(), true, &mut shown);
        away.snapshot.pads.clear();
        shown_by(away, true, &mut shown);

        // What changes between two views.
        let stopped = view(None, Hiding::Service);
        let running = view(Some(Phase::Running), Hiding::Service);
        let held = view(Some(Phase::Held), Hiding::Service);
        said(running.news(&stopped), &mut shown);
        said(held.news(&stopped), &mut shown);
        said(stopped.news(&running), &mut shown);
        said(running.news(&held), &mut shown);
        said(
            view(Some(Phase::Running), Hiding::Grab).news(&view(None, Hiding::Grab)),
            &mut shown,
        );
        let mut again = running.clone();
        again.snapshot.setups[0].start = 2;
        said(again.news(&running), &mut shown);
        let mut failed = view(Some(Phase::Failed), Hiding::Service);
        said(failed.news(&running), &mut shown);
        failed.snapshot.setups[0].reason = None;
        said(failed.news(&running), &mut shown);
        // A setup held, by how many pads left, how many are still
        // there, and how many virtual pads stay.
        for sinks in [1, 2] {
            for present in [
                &[false][..],
                &[false, false],
                &[false, true],
                &[false, true, true],
            ] {
                let before = of_pads(Phase::Running, &vec![true; present.len()], sinks);
                said(
                    of_pads(Phase::Held, present, sinks).news(&before),
                    &mut shown,
                );
            }
        }
        // Pads that can't rumble: one, and two.
        for silent in [1, 2] {
            let mut quiet = of_pads(Phase::Running, &[true, true], 1);
            for pad in quiet.snapshot.pads.iter_mut().take(3).skip(3 - silent - 1) {
                pad.rumble = Some(false);
            }
            quiet.snapshot.setups[0].sources[1].pad = Some("address:8bitdo".to_string());
            said(quiet.news(&stopped), &mut shown);
        }
        // Steam Controllers the hiding service can't hide: one, and two;
        // and one in the pads' menu, which buzzes only through a profile.
        for steam in [1, 2] {
            let none = with_steam(None, Hiding::Service, steam);
            said(
                with_steam(Some(Phase::Running), Hiding::Service, steam).news(&none),
                &mut shown,
            );
        }
        let mut steam = numbered(with_steam(None, Hiding::Service, 1));
        steam.snapshot.pads[0].connected = true;
        steam.snapshot.pads[0].rumble = Some(false);
        steam.snapshot.pads[0].identify = false;
        shown_by(steam, true, &mut shown);
        // A profile with audio, none to be had, and a pad with no card.
        let mut silent = numbered(view(Some(Phase::Running), Hiding::Service));
        silent
            .snapshot
            .daemon
            .as_mut()
            .expect("a view has a daemon")
            .audio = Audio::Off {
            reason: "404".to_string(),
        };
        silent.snapshot.setups[0].sinks[0].speakers = vec!["assist".to_string()];
        silent.snapshot.setups[0].sources[0].no_card = true;
        // And pads a game may see beside the virtual one.
        silent.snapshot.setups[0].sinks[0].identity = "dualsense".to_string();
        for pad in &mut silent.snapshot.pads {
            (pad.vendor, pad.hidden) = (0x054c, false);
        }
        shown_by(silent, true, &mut shown);
        // A pad no setup uses, coming and going.
        let mut left = stopped.clone();
        left.snapshot.pads[1].connected = false;
        said(left.news(&stopped), &mut shown);
        said(stopped.news(&left), &mut shown);

        said(state::daemon_news(Some(true), false, true), &mut shown);
        said(state::daemon_news(Some(true), false, false), &mut shown);
        said(state::daemon_news(Some(false), true, false), &mut shown);
        said([state::restarted("couch")], &mut shown);
        for running in [true, false] {
            said([state::untaken("couch", &404, running)], &mut shown);
        }

        // What a click that came to nothing says.
        let name = || "couch".to_string();
        for action in [
            Action::Start(name()),
            Action::Stop(name()),
            Action::Select {
                setup: name(),
                node: name(),
                choice: name(),
            },
            Action::Identify(name()),
            Action::Forget(name()),
            Action::Put {
                name: name(),
                toml: String::new(),
                identify: None,
            },
        ] {
            shown.extend(crate::couldnt(&action));
        }
        for step in [Step::Connecting, Step::Addressing, Step::Asking] {
            let failure = Failure {
                step,
                error: anyhow::anyhow!("404"),
            };
            shown.push(failure.said());
        }
        shown.push(crate::settings_summary());
        let (notifier, mut toasts) = Notifier::capturing(NotificationSettings::default());
        notifier.notify_test();
        said(toasts.try_recv(), &mut shown);

        let asked = ASKED.take().expect("collecting since the test began");
        for text in &shown {
            let outside = outside_messages(text);
            assert!(
                !outside.chars().any(char::is_alphabetic),
                "{text:?} shows {outside:?} without asking gettext for it"
            );
        }

        let models = ctrlassist::interface::take_messages();
        let models_template = template_at(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../ctrlassist/lang/ctrlassist-interface.pot"
        ));
        let unextracted: Vec<_> = models
            .iter()
            .filter(|msgid| !models_template.contains(**msgid))
            .collect();
        assert!(
            unextracted.is_empty(),
            "asked of the interface model, and not in its template (run `just i18n-extract`): \
             {unextracted:?}"
        );
        let extracted = template();
        let asked: BTreeSet<String> = asked.into_iter().map(str::to_owned).collect();
        let unextracted: Vec<_> = asked.difference(&extracted).collect();
        assert!(
            unextracted.is_empty(),
            "asked for, and not in the template (run `just i18n-extract`; a message is a \
             string literal): {unextracted:?}"
        );
        // A way of hiding from a later release is one this build can't
        // make a view of.
        let unshown: Vec<_> = extracted
            .difference(&asked)
            .filter(|msgid| !msgid.starts_with("Hiding: {0} · "))
            .collect();
        assert!(
            unshown.is_empty(),
            "in the template, and shown by nothing this test renders: {unshown:?}"
        );
    }

    /// The messages of the tray's committed template.
    fn template() -> BTreeSet<String> {
        template_at(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/lang/ctrlassist-tray.pot"
        ))
    }

    /// The messages of the template at `path`.
    fn template_at(path: &str) -> BTreeSet<String> {
        let template = std::fs::read_to_string(path).unwrap();
        template
            .lines()
            .filter_map(|line| line.strip_prefix("msgid \"")?.strip_suffix('"'))
            .filter(|msgid| !msgid.is_empty())
            .map(|msgid| msgid.replace("\\\"", "\"").replace("\\\\", "\\"))
            .collect()
    }

    #[test]
    fn the_catalogs_are_under_the_binarys_prefix() {
        for (exe, catalogs) in [
            ("/usr/bin/ctrlassist", "/usr/share/locale"),
            ("/app/bin/ctrlassist", "/app/share/locale"),
            (
                "/nix/store/abc-ctrlassist/bin/ctrlassist",
                "/nix/store/abc-ctrlassist/share/locale",
            ),
            ("/work/target/debug/ctrlassist", "/work/target/share/locale"),
        ] {
            assert_eq!(catalog_dir(Path::new(exe)), Some(PathBuf::from(catalogs)));
        }
        assert_eq!(catalog_dir(Path::new("/ctrlassist")), None);
    }

    /// The locale the lookup test runs its child under. glibc reads no
    /// catalog in `C` or `C.UTF-8`, so it has to be a real one.
    const LOCALE: &str = "en_US.UTF-8";
    const CHILD: &str = "CTRLASSIST_TRAY_I18N_CATALOGS";

    /// The real lookup: a catalog compiled by `msgfmt`, bound as `init`
    /// binds it, translates a message. It runs in a child process, as a
    /// second run of this test, so that this process's locale and
    /// environment stay as every other test expects them.
    #[test]
    fn a_bound_catalog_translates() {
        if let Some(catalogs) = std::env::var_os(CHILD) {
            // SAFETY: this process runs this one test, and libtest's main
            // thread only waits for it.
            let locale = unsafe { start(Some(Path::new(&catalogs))) }.unwrap();
            assert!(
                locale.is_some(),
                "the {LOCALE} locale isn't installed, and this test needs it (docs/testing.md)"
            );
            assert_eq!(gettext("Settings"), "Sëttïngs");
            assert_eq!(gettext("Stop"), "Stop");
            return;
        }

        let catalogs = tempfile::tempdir().unwrap();
        let messages = catalogs.path().join("xx/LC_MESSAGES");
        std::fs::create_dir_all(&messages).unwrap();
        let po = catalogs.path().join("xx.po");
        std::fs::write(
            &po,
            "msgid \"\"\nmsgstr \"Content-Type: text/plain; charset=UTF-8\\n\"\n\n\
             msgid \"Settings\"\nmsgstr \"Sëttïngs\"\n",
        )
        .unwrap();
        let compiled = Command::new("msgfmt")
            .arg("--check")
            .arg("-o")
            .arg(messages.join(format!("{DOMAIN}.mo")))
            .arg(&po)
            .status()
            .expect("gettext's msgfmt on PATH, which this test needs (docs/testing.md)");
        assert!(compiled.success());

        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "i18n::tests::a_bound_catalog_translates"])
            .env(CHILD, catalogs.path())
            .env("LC_ALL", LOCALE)
            .env("LANGUAGE", "xx")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&child.stdout);
        assert!(
            child.status.success() && said.contains("1 passed"),
            "the child's run of this test: {said}{}",
            String::from_utf8_lossy(&child.stderr)
        );
    }

    /// The directory `just i18n-pseudo-tray` wrote its catalog under,
    /// where this test's page goes too.
    const PSEUDO: &str = "CTRLASSIST_TRAY_I18N_PSEUDO";

    /// What a tray shows of a few states, read through gettext from the
    /// made-up catalog as an installed tray reads a language's, and
    /// written as a page to look at: a word of the tray's own that is
    /// still plain English there isn't a message.
    #[test]
    #[ignore = "`just i18n-pseudo-tray` runs it, with the catalog it wrote"]
    fn the_tray_in_a_made_up_language() {
        use std::fmt::Write as _;

        let out = PathBuf::from(std::env::var_os(PSEUDO).expect("set by `just i18n-pseudo-tray`"));
        // SAFETY: this process runs this one test, and libtest's main
        // thread only waits for it.
        let locale = unsafe { start(Some(&out.join("locale"))) }.unwrap();
        assert!(locale.is_some(), "the session's locale isn't installed");
        assert_ne!(
            gettext("Settings"),
            "Settings",
            "the made-up catalog wasn't read: gettext reads none under the C locale"
        );

        let stopped = view(None, Hiding::Service);
        let running = view(Some(Phase::Running), Hiding::Service);
        let held = view(Some(Phase::Held), Hiding::Grab);
        let failed = view(Some(Phase::Failed), Hiding::Looking);
        let mut page = String::new();
        for (state, heard, view) in [
            ("no daemon heard of yet", false, View::default()),
            ("no daemon", true, View::default()),
            ("nothing running", true, stopped.clone()),
            ("running", true, running.clone()),
            ("held", true, held.clone()),
            ("failed", true, failed.clone()),
        ] {
            let (actions, _clicked) = tokio::sync::mpsc::unbounded_channel();
            let mut tray = PadTray::new(actions);
            if heard {
                tray.hear();
            }
            tray.see(view);
            let _ = writeln!(
                page,
                "== {state} ==\n{}\n\n{}\n\n{}",
                tray.title(),
                tray.tool_tip().description,
                menu::outline(&tray.entries())
            );
        }
        let _ = writeln!(page, "== notifications ==");
        let news = [
            running.news(&stopped),
            held.news(&running),
            running.news(&held),
            failed.news(&running),
            stopped.news(&running),
            state::daemon_news(Some(true), false, true)
                .into_iter()
                .collect(),
            state::daemon_news(Some(false), true, false)
                .into_iter()
                .collect(),
            vec![state::untaken("couch", &"the daemon's reason", false)],
        ];
        for toast in news.into_iter().flatten() {
            let _ = writeln!(page, "{}\n    {}", toast.summary, toast.body);
        }
        std::fs::write(out.join("tray.txt"), page).unwrap();
    }
}
