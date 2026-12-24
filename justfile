# CtrlAssist project tasks
#
# Run `just` (or `just --list`) to see all recipes, grouped by purpose.
# This justfile is the canonical source of truth for project commands:
# prek hooks, editor tasks and CI workflows all dispatch through here.
# A recipe is added in the commit that first gives it something to check.

set shell := ["bash", "-euo", "pipefail", "-c"]

# Default recipe: list all available recipes, grouped.
default:
    @just --list --unsorted

# --- Quality checks (prek hooks) ----------------------------------------

# Shared build + clippy scope, kept in one place so the two recipes can't
# drift: test profile, whole workspace, all targets + all features.
check_flags := "--profile test --workspace --all-targets --all-features"

# The gates deny warnings through cargo's `build.warnings` rather than
# `-- -D warnings`: it covers clippy, test and rustdoc builds alike, fails
# replayed (cached) warnings too, and toggling it doesn't invalidate the
# build cache. It is set in the recipes that lint (clippy, doc, test-ci),
# clippy running rustc's lints too, and never in `.cargo/config.toml`,
# which the Nix package build reads with nixpkgs' compiler. Local `cargo
# build` and `cargo run` stay warn-only.
deny_warnings := "CARGO_BUILD_WARNINGS=deny"

# Format all Rust (rustfmt) and TOML (tombi; config in .config/tombi.toml)
[group('check')]
fmt:
    cargo fmt
    tombi format --quiet

# Build the workspace (test profile, all targets, all features)
[group('check')]
build:
    cargo build {{ check_flags }}

# Run clippy with warnings denied
[group('check')]
clippy:
    {{ deny_warnings }} cargo clippy {{ check_flags }}

# `--no-deps`: only the workspace's own docs are checked. `--profile test`
# reuses the dependency metadata `just clippy` built.
#
# Build the API docs with warnings denied
[group('check')]
doc:
    {{ deny_warnings }} cargo doc --profile test --workspace --no-deps --all-features

# cargo-shear parses the sources (no build), so it runs in seconds; false
# positives go under a crate's `[package.metadata.cargo-shear] ignored`,
# with a comment saying why.
#
# Find unused or misplaced dependencies
[group('check')]
shear:
    cargo shear --deny-warnings

# `-D unnecessary-skip -D unmatched-skip` make a stale skip-list entry an
# error too, so the list can't outlive the duplicates it excuses.
#
# Check licenses, one version per crate, and that everything comes from crates.io or an allowed fork
[group('check')]
deny:
    cargo deny --config packaging/licensing/deny.toml check \
        -D unnecessary-skip -D unmatched-skip licenses bans sources

# typos doesn't search `.config/` yet, so the config path is explicit.
#
# Spell-check code, docs and identifiers, enforcing American English
[group('check')]
typos:
    typos --config .config/typos.toml

# nextest runs each test in its own process; doc tests need cargo itself.
#
# Run the tests (nextest, then doc tests)
[group('check')]
test:
    cargo nextest run --workspace --all-features
    cargo test --workspace --all-features --doc

# Its config is `.config/actionlint.yaml`; actionlint only looks under
# .github/ by itself, so the path is passed.
#
# Lint the GitHub workflows: syntax, expressions, runner labels, and their `run:` lines
[group('check')]
actionlint:
    actionlint -config-file .config/actionlint.yaml

# Without a GitHub token in GH_TOKEN it runs offline and says so.
#
# Audit the workflows and the Dependabot config for security problems
[group('check')]
zizmor:
    zizmor .github/

# Run every local gate
[group('check')]
check: deny shear typos actionlint zizmor metainfo desktop-entry licenses-html i18n-check fmt build clippy doc test

# --- CI ------------------------------------------------------------------
#
# What the workflows run, so that a CI failure reproduces locally.

# The line coverage the workspace must keep. Raise it with `just cov` when
# coverage rises; never lower it. Set once, in November 2026, to what CI
# first measured: the figure before it had never been met there.
cov_baseline_lines := "91"

# Kept out of the coverage figure: test infrastructure; the hiding
# service's own files, which need its user, its udev rule and real device
# nodes, and are exercised by the virtual machine checks, its client and
# wire format being counted; and the two files of the tray that need a desktop's
# session bus, which hold only what puts the rest on a desktop; and the
# screenshot tool, which is run and looked at, not tested.
cov_exclude := "--ignore-filename-regex 'ctrlassist-test/|ctrlassist-hider/src/(main|activation|seat|pad|hide)\\.rs|ctrlassist-tray/src/(desktop|service)\\.rs|ctrlassist-gui-app/src/bin/screenshots\\.rs'"

# Advisories and yanked crates, which change without the lockfile changing.
#
# Check the dependencies against the RustSec advisory database
[group('ci')]
audit:
    cargo deny --config packaging/licensing/deny.toml check advisories

# Where `_cov-collect` records the test run's exit status, so the report
# recipes can still render coverage after a failure and then exit with it.
cov_status := "target/llvm-cov-target/cov-test-status"

# Fail with the recorded test status, if the run had failures.
cov_verdict := 'status=$(cat ' + cov_status + ' 2>/dev/null || echo 1); if [ "$status" != 0 ]; then echo "tests failed (exit $status) - coverage reflects a failing run" >&2; exit "$status"; fi'

# Run the tests under coverage instrumentation, for the cov-* recipes.
# Every test runs (`--no-fail-fast`) and a failure is recorded rather
# than aborting, so the report recipes still render what ran; they exit
# with the recorded status afterwards. The gate (`test-ci`) stays
# fail-fast. TisVlay's recipes.
[private]
_cov-collect:
    #!/usr/bin/env bash
    set -uo pipefail
    export CARGO_PROFILE_DEV_DEBUG=line-tables-only
    # A binary left by an earlier build counts as code never run.
    cargo llvm-cov clean --workspace
    status=0
    cargo llvm-cov --no-report nextest --workspace --all-features --no-fail-fast || status=$?
    cargo test --workspace --all-features --doc || { rc=$?; [ "$status" = 0 ] && status=$rc; }
    mkdir -p "$(dirname {{ cov_status }})"
    echo "$status" > {{ cov_status }}

# Print a coverage summary
[group('coverage')]
cov: _cov-collect
    cargo llvm-cov report {{ cov_exclude }} --summary-only
    @{{ cov_verdict }}

# Write an HTML coverage report and open it
[group('coverage')]
cov-html: _cov-collect
    cargo llvm-cov report {{ cov_exclude }} --html --open
    @{{ cov_verdict }}

# Write lcov.info for an editor's coverage gutters
[group('coverage')]
cov-lcov: _cov-collect
    cargo llvm-cov report {{ cov_exclude }} --lcov --output-path lcov.info
    @echo "Wrote lcov.info."
    @{{ cov_verdict }}

# A failing test run fails the ratchet before any comparison: partial
# coverage must neither pass nor move the baseline.
#
# Fail if line coverage is below `lines` percent (default: the floor)
[group('coverage')]
cov-ratchet lines=cov_baseline_lines: _cov-collect
    @{{ cov_verdict }}
    cargo llvm-cov report {{ cov_exclude }} --fail-under-lines {{ lines }} --summary-only

# One instrumented build serves clippy, the tests and the report:
# `show-env` routes every later cargo command through cargo-llvm-cov, so
# the stages share a target directory instead of compiling twice.
#
# What CI runs: clippy, nextest and doc tests under coverage, then the floor
[group('ci')]
test-ci:
    #!/usr/bin/env bash
    set -euo pipefail
    export CARGO_PROFILE_DEV_DEBUG=line-tables-only
    export {{ deny_warnings }}
    export CARGO_TARGET_DIR=target/llvm-cov-target
    export NEXTEST_PROFILE=ci
    eval "$(cargo llvm-cov show-env --sh)"
    cargo llvm-cov clean --workspace
    cargo clippy --workspace --all-targets --all-features
    cargo nextest run --workspace --all-features
    cargo test --workspace --all-features --doc
    cargo llvm-cov report {{ cov_exclude }} --lcov --output-path lcov.info
    cargo llvm-cov report {{ cov_exclude }} \
        --fail-under-lines {{ cov_baseline_lines }} --summary-only

# The flake's `msrv-rust` toolchain (read from Cargo.toml's `rust-version`)
# goes first on PATH. No `--ignore-rust-version`: the toolchain is the
# floor, so a dependency that outgrows it fails here.
#
# Check the workspace on its oldest supported compiler
[group('ci')]
msrv:
    #!/usr/bin/env bash
    set -euo pipefail
    tc=$(nix build --no-link --print-out-paths .#msrv-rust)
    PATH="$tc/bin:$PATH" cargo check --workspace --all-targets --all-features --target-dir target/msrv

# The checks are in packaging/nix/test-*.nix. Each boots a NixOS virtual
# machine, so they need KVM and take a minute or two.
#
# `appimage` tries the file `just package-appimage` last made, which no
# flake can see: it is named in the environment, and the check is there
# only where it is.
#
# Run one virtual machine check, such as `just vm platform`
[group('ci')]
vm name:
    #!/usr/bin/env bash
    set -euo pipefail
    impure=()
    if [ {{ quote(name) }} = appimage ]; then
        version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
        export CTRLASSIST_APPIMAGE=$PWD/target/{{ _package_triple }}/dist/ctrlassist-$version-{{ package_arch }}.AppImage
        [ -e "$CTRLASSIST_APPIMAGE" ] || { echo "$CTRLASSIST_APPIMAGE isn't there: run just package-appimage" >&2; exit 1; }
        impure=(--impure)
    fi
    system=$(nix eval --raw --impure --expr builtins.currentSystem)
    nix build "${impure[@]}" ".#checks.$system."{{ quote(name) }} --print-build-logs

# --- Dev -----------------------------------------------------------------
#
# Run the stack from the build tree. The socket is the installed daemon's
# own, in the user's runtime directory, unless CTRLASSIST_SOCKET names
# another, so a dev daemon and an installed one don't run side by side by
# accident. With neither a runtime directory nor CTRLASSIST_SOCKET, each
# of these refuses to start.

_socket := env("CTRLASSIST_SOCKET", "")
_socket_flag := if _socket == "" { "" } else { "--socket " + quote(_socket) }

# What the dev daemon remembers and keeps is apart from an installed daemon's.
state_dir := env("CTRLASSIST_STATE_DIR", justfile_directory() / "target/dev-state")
config_dir := env("CTRLASSIST_CONFIG_DIR", justfile_directory() / "target/dev-config")

# RELEASE=true runs optimized builds.
_dev_profile := if env("RELEASE", "false") == "true" { "release" } else { "test" }
_daemon_log := "info,ctrlassist_daemon=debug,ctrlassist_protocol=debug,zenoh=warn"
_gui_log := "info,ctrlassist_gui=debug,slint=warn,winit=warn"
gui_mcp := env("GUI_MCP", "true")
gui_live := env("GUI_LIVE", "true")

# With `just hider-dev` running in another terminal, a setup's pads are
# hidden through it; without, they are grabbed.
#
# Start the daemon
[group('dev')]
daemon-start:
    RUST_LOG="{{ _daemon_log }}" \
        cargo run --profile {{ _dev_profile }} --bin ctrlassist -- service daemon \
        {{ _socket_flag }} --state-dir "{{ state_dir }}" --config-dir "{{ config_dir }}" \
        --hider-socket "{{ hider_dev_socket }}"

# Start the tray against the dev daemon
[group('dev')]
tray-start: i18n-compile
    cargo run --profile {{ _dev_profile }} --bin ctrlassist -- service tray {{ _socket_flag }}

# GUI_MCP and GUI_LIVE (both on unless set to "false") build with
# Slint's MCP server, on http://127.0.0.1:9315/mcp, and with live
# preview, which reloads ui/*.slint from disk on every save without a
# rebuild. Both are features of the slint dependency passed on the
# command line, so a plain build never carries them. The test profile
# keeps the element ids the MCP server needs (ctrlassist-gui's build.rs).
#
# Start the settings window against the dev daemon
[group('dev')]
gui-start:
    #!/usr/bin/env bash
    set -euo pipefail
    env_prefix=(RUST_LOG="{{ _gui_log }}")
    features=()
    if [ "{{ gui_mcp }}" = "true" ]; then
        env_prefix+=(SLINT_MCP_PORT=9315)
        features+=("slint/mcp")
    fi
    if [ "{{ gui_live }}" = "true" ]; then
        env_prefix+=(SLINT_LIVE_PREVIEW=1)
        features+=("slint/live-preview")
    fi
    feature_arg=()
    if [ "${#features[@]}" -gt 0 ]; then
        feature_arg=(--features "$(IFS=,; echo "${features[*]}")")
    fi
    # `env`, since bash doesn't take assignments out of an array
    # expansion as environment assignments.
    env "${env_prefix[@]}" \
        cargo run -p ctrlassist-gui-app "${feature_arg[@]}" --profile {{ _dev_profile }} --bin ctrlassist-gui -- \
            {{ _socket_flag }}

# The hiding service from `just hider-dev` runs as its own user and is
# left alone: Ctrl-C in its own terminal stops it.
#
# Kill the dev daemon, tray and settings window
[group('dev')]
stop-all:
    # Matched on the dev build's path, so an installed daemon keeps running.
    -pkill -f 'target/(debug|release)/ctrlassist service (daemon|tray)'
    -pkill -f 'target/(debug|release)/ctrlassist-gui'
    # SIGTERM returns at once; wait until the processes are gone so a
    # start that follows can't race the exit. The daemon stops its setups
    # and restores their pads on the way out. Five seconds at most, so a
    # stuck process can't wedge the recipe.
    @timeout 5 sh -c 'while pgrep -f "target/(debug|release)/(ctrlassist service (daemon|tray)|ctrlassist-gui)" > /dev/null; do sleep 0.1; done' || true

# Run the CLI against the dev daemon, such as `just cli status`
[group('dev')]
cli *args:
    cargo run --quiet --profile {{ _dev_profile }} --bin ctrlassist -- {{ _socket_flag }} {{ args }}

# It also gates: `--fail` stops on any crate whose license `about.toml`
# doesn't accept, so a dependency that brings a new license is noticed
# when it arrives, not when a package is built.
#
# Write the third-party license bundle the packages ship
[group('check')]
licenses-html:
    cargo about generate \
        --config packaging/licensing/about.toml \
        --workspace --all-features --locked --fail \
        packaging/licensing/about.html.hbs \
        -o packaging/licensing/THIRD-PARTY-LICENSES.html

# --- Translations -------------------------------------------------------
#
# Two crates are translatable, each with a gettext domain and a template
# of its own: `ctrlassist-gui`, the settings window, whose template
# Slint's `@tr("…")` in the `.slint` files and `gettext("…")` in the code
# that drives them share, and `ctrlassist-tray`, whose recipes follow
# the window's. Only English ships: what a first translation needs is
# in docs/i18n.md.

gui_lang_dir := "crates/ctrlassist-gui/lang"
gui_pot := gui_lang_dir + "/ctrlassist-gui.pot"
gui_domain := "ctrlassist-gui"

# xgettext reads the Rust, slint-tr-extractor adds the `.slint` files'
# strings to what it wrote, and msgcat rewrites the whole. The template
# is made the same from the same sources, so that `i18n-check` can
# compare it: the files are read in a fixed order, the creation date is
# left out, and a string says which file it is from and not which line,
# which every edit above it would move.
#
# The settings window's template, written to `pot`
[private]
_i18n-pot pot:
    @mkdir -p "$(dirname {{ pot }})"
    xgettext --language=Rust --keyword=gettext --keyword=ngettext:1,2 \
        --from-code=UTF-8 --force-po --package-name={{ gui_domain }} \
        --copyright-holder='CtrlAssist contributors' \
        --output={{ pot }} \
        $(find crates/ctrlassist-gui-app/src -name '*.rs' | LC_ALL=C sort)
    slint-tr-extractor --join-existing --default-domain={{ gui_domain }} \
        --package-name={{ gui_domain }} \
        -o {{ pot }} \
        $(find crates/ctrlassist-gui/ui -name '*.slint' | LC_ALL=C sort)
    sed --in-place \
        -e '/^"POT-Creation-Date: /d' \
        -e 's/charset=CHARSET/charset=UTF-8/' \
        {{ pot }}
    msgcat --add-location=file --output-file={{ pot }} {{ pot }}

# Rewrite the settings window's and the tray's translation templates from their sources
[group('check')]
i18n-extract: (_i18n-pot gui_pot) (_i18n-tray-pot tray_pot)
    @echo "Wrote {{ gui_pot }} and {{ tray_pot }}: review and commit."

_i18n_check_pot := "target/i18n-check/ctrlassist-gui.pot"
_i18n_check_tray_pot := "target/i18n-check/ctrlassist-tray.pot"

# It extracts both beside the build output and compares each with the
# tracked file, so it changes nothing in the tree: a stale template
# fails and stays as it was, for `just i18n-extract` to rewrite.
#
# Fail if a translation template is stale
[group('check')]
i18n-check: (_i18n-pot _i18n_check_pot) (_i18n-tray-pot _i18n_check_tray_pot)
    diff --unified {{ gui_pot }} {{ _i18n_check_pot }} \
        || { echo "{{ gui_pot }} is stale: run \`just i18n-extract\` and commit it" >&2; exit 1; }
    diff --unified {{ tray_pot }} {{ _i18n_check_tray_pot }} \
        || { echo "{{ tray_pot }} is stale: run \`just i18n-extract\` and commit it" >&2; exit 1; }

# The catalog is every string of the template with its vowels accented
# and brackets around it, for a locale named `xx` that is nobody's, kept
# out of git. A string still in plain English in the pictures is one
# that isn't translatable, and one cut short has no room to grow.
# gettext looks at LANGUAGE under any locale but C and C.UTF-8, so the
# session's own has to be another, as a desktop's is.
#
# Draw the settings window's screenshots in a made-up language
[group('dev')]
i18n-pseudo out="target/i18n-pseudo":
    @mkdir -p {{ gui_lang_dir }}/xx/LC_MESSAGES
    msgen {{ gui_pot }} \
        | LC_ALL=C.UTF-8 msgfilter --keep-header sed \
            -e 'y/aeiouAEIOU/áéíóúÁÉÍÓÚ/' -e '1s/^/[/' -e '$s/$/]/' \
        | msgfmt --output-file={{ gui_lang_dir }}/xx/LC_MESSAGES/{{ gui_domain }}.mo -
    LANGUAGE=xx cargo run --package ctrlassist-gui-app \
        --features screenshots --bin ctrlassist-screenshots -- {{ out }}
    @echo "Drew {{ out }}/ in the made-up language: look at each picture."

tray_lang_dir := "crates/ctrlassist-tray/lang"
tray_domain := "ctrlassist-tray"
tray_pot := tray_lang_dir / tray_domain + ".pot"

# `gettext` is the only keyword: the crate's own lookup, which every
# message goes through. A comment that starts with "Translators:" above
# a call goes to the translator. Made the same from the same sources, as
# the window's is, and unwrapped, so that a message is one line.
#
# The tray's template, written to `pot`
[private]
_i18n-tray-pot pot:
    @mkdir -p "$(dirname {{ pot }})"
    xgettext --language=Rust --keyword --keyword=gettext \
        --add-comments=Translators: --no-wrap \
        --from-code=UTF-8 --force-po --package-name={{ tray_domain }} \
        --copyright-holder='CtrlAssist contributors' \
        --output={{ pot }} \
        $(find crates/ctrlassist-tray/src -name '*.rs' | LC_ALL=C sort)
    sed --in-place \
        -e '/^"POT-Creation-Date: /d' \
        -e 's/charset=CHARSET/charset=UTF-8/' \
        {{ pot }}
    msgcat --add-location=file --no-wrap --output-file={{ pot }} {{ pot }}

# Where the compiled catalogs go: `share/locale` beside the build's
# profile directories, which is where a binary under `target/` looks for
# them (its prefix's `share/locale`), and where the packages take each
# from for /usr/share/locale.
locale_dir := "target/share/locale"

# Starts from nothing each time, so a language that left the tree leaves
# the directory too; a catalog that doesn't pass `msgfmt --check` fails
# it. With no language in the tree it makes the directory alone.
#
# Compile the tray's .po files into the catalogs a dev tray and the packages read
[group('check')]
i18n-compile:
    #!/usr/bin/env bash
    set -euo pipefail
    rm -rf "{{ locale_dir }}"
    mkdir -p "{{ locale_dir }}"
    for po in {{ tray_lang_dir }}/*/LC_MESSAGES/{{ tray_domain }}.po; do
        [ -f "$po" ] || continue
        messages="{{ locale_dir }}/$(basename "$(dirname "$(dirname "$po")")")/LC_MESSAGES"
        mkdir -p "$messages"
        msgfmt --check -o "$messages/{{ tray_domain }}.mo" "$po"
    done

# nfpm takes a catalog by its own line in the command's Cargo.toml, so a
# language compiled and not listed there would be left out of the deb,
# the rpm and the Arch package without a word.
#
# Fail if a compiled catalog isn't among the packages' contents
[private]
_i18n-packaged: i18n-compile
    @for mo in $(find {{ locale_dir }} -name '*.mo' | LC_ALL=C sort); do \
        grep --quiet --fixed-strings "src = \"$mo\"" crates/ctrlassist-cli/Cargo.toml \
            || { echo "$mo has no line in the nfpm contents of crates/ctrlassist-cli/Cargo.toml" >&2; exit 1; }; \
    done

# The window's made-up language, for the tray: its catalog is written
# under `out`, and one test of the tray's reads it through gettext as an
# installed tray would and writes what a tray shows of a few states,
# title, tooltip, menu and notifications, to `out`/tray.txt. Nothing is
# put on a panel, so it shows what isn't a message and not what is cut
# short. It needs a session locale other than C, as `i18n-pseudo` does.
#
# Write what the tray shows in a made-up language
[group('dev')]
i18n-pseudo-tray out="target/i18n-pseudo":
    @mkdir -p {{ out }}/locale/xx/LC_MESSAGES
    msgen {{ tray_pot }} \
        | LC_ALL=C.UTF-8 msgfilter --keep-header sed \
            -e 'y/aeiouAEIOU/áéíóúÁÉÍÓÚ/' -e '1s/^/[/' -e '$s/$/]/' \
        | msgfmt --output-file={{ out }}/locale/xx/LC_MESSAGES/{{ tray_domain }}.mo -
    CTRLASSIST_TRAY_I18N_PSEUDO="$(realpath {{ out }})" LANGUAGE=xx cargo test --package ctrlassist-tray --lib \
        -- --ignored --exact i18n::tests::the_tray_in_a_made_up_language
    @echo "Wrote {{ out }}/tray.txt in the made-up language: read it."

# --- Docs ----------------------------------------------------------------
#
# The user guide is an mdBook under docs/book. The pages under
# src/generated are written from the code they document.

generated_docs := "docs/book/src/generated"

# The mdbook-mermaid JS assets are gitignored and made again each build.
#
# Build the user guide into docs/book/book/
[group('docs')]
docs-build:
    mdbook-mermaid install docs/book
    mdbook build docs/book

# External links are skipped, so the check needs no network and gives the
# same answer each time.
#
# Check local links and heading anchors in the built guide
[group('docs')]
docs-links: docs-build
    lychee --offline --include-fragments=anchor-only \
        --root-dir "$PWD/docs/book/book" docs/book/book/

# The real window, filled from made-up state and drawn off screen, so no
# display or daemon is needed. The fonts and icons are this machine's, so
# the pictures aren't the same bytes everywhere and nothing compares them:
# run it when the window changes, look at them, and commit them.
#
# Make the user guide's screenshots of the settings window
[group('docs')]
docs-screenshots:
    cargo run --package ctrlassist-gui-app --features screenshots --bin ctrlassist-screenshots -- docs/screenshots

# The evdev crate's own tests, run as root in a virtual machine so that
# the keyboards they make and grab are never this desktop's
# (packaging/nix/evdev-tests.nix). Prints each test binary's result.
#
# Run a checkout of the evdev fork's tests in a virtual machine
[group('ci')]
evdev-test checkout="../evdev":
    #!/usr/bin/env bash
    set -euo pipefail
    src="$(realpath "{{ checkout }}")"
    # Made again each time: the crate keeps none, and one left from
    # another branch may not match this one's manifest.
    cargo generate-lockfile --manifest-path "$src/Cargo.toml"
    system="$(nix eval --raw --impure --expr builtins.currentSystem)"
    out="$(nix build --no-link --print-out-paths --impure --expr "
      import ./packaging/nix/evdev-tests.nix {
        pkgs = (builtins.getFlake \"git+file://$PWD\").inputs.nixpkgs.legacyPackages.$system;
        src = /. + \"$src\";
      }")"
    failed=0
    for report in "$out"/*.txt; do
        echo "== $(basename "$report" .txt)"
        grep -E '^test |^test result|panicked' "$report" || true
        grep -q '^exit=0$' "$report" || failed=1
    done
    exit "$failed"

# The tray's icon, tip and menu are drawn by the desktop, so their
# pictures come from a Plasma session in a virtual machine
# (packaging/nix/shots-tray.nix), which wants KVM.
#
# Make the user guide's screenshots of the tray
[group('docs')]
docs-tray-shots:
    #!/usr/bin/env bash
    set -euo pipefail
    shots="$(nix build --no-link --print-out-paths .#tray-shots)"
    install -m 644 "$shots"/system_tray_{hover,menu}.png docs/screenshots/

# The same scene on this machine's own desktop, to look at by hand. It is
# set apart from the machine's own: a
# daemon and a tray of their own, with their own socket, state, profiles
# and settings under target/tray-stage, two made-up pads, and a profile named `couch`
# running on them, with a second, `desk`, that isn't. The pads are
# grabbed, not hidden: no hiding service is asked. The daemon lists every
# pad on the machine, so unplug real ones to keep them out of the
# picture, and look for a second tray icon beside the dev stack's own.
# Ctrl-C ends it all. `just docs-tray-stage held` takes the assist's pad
# away once the profile runs, which leaves its setup held.
#
# Set the tray's scene on this desktop, to look at by hand
[group('docs')]
docs-tray-stage state="running": i18n-compile
    #!/usr/bin/env bash
    set -euo pipefail
    case "{{ state }}" in
        running | held) ;;
        *)
            echo "docs-tray-stage: state is running or held, not '{{ state }}'" >&2
            exit 2
            ;;
    esac
    stage="{{ justfile_directory() }}/target/tray-stage"
    socket="$stage/zenoh.sock"
    rm -rf "$stage"
    mkdir -p "$stage"
    cargo build --quiet --package ctrlassist-cli --package ctrlassist-test
    trap 'kill $(jobs -p) 2> /dev/null || true' EXIT
    target/debug/ctrlassist-fixture fake-dualsense --real > /dev/null &
    assist=$!
    target/debug/ctrlassist-fixture fake-pad --name "Xbox Wireless Controller" \
        --vendor 045e --product 0b13 > /dev/null &
    target/debug/ctrlassist service daemon --socket "$socket" \
        --state-dir "$stage/state" --config-dir "$stage/config" \
        --hider-socket "$stage/no-hider.sock" --test-pads 2> "$stage/daemon.log" &
    daemon=$!
    # Until the daemon answers, or has gone, which its log says why.
    until target/debug/ctrlassist status --socket "$socket" > /dev/null 2>&1; do
        if ! kill -0 "$daemon" 2> /dev/null; then
            echo "The staged daemon ended as it started; see $stage/daemon.log." >&2
            exit 1
        fi
        sleep 0.1
    done
    printf '%s\n' 'mode = "priority"' 'primary = "model:045e:0b13"' 'assist = "02:ca:7e:00:00:01"' \
        'identity = "dualsense"' 'assist-gyro = "right-bumper"' > "$stage/couch.toml"
    printf '%s\n' 'mode = "multicast"' 'pad = "model:045e:0b13"' 'outputs = 2' > "$stage/desk.toml"
    target/debug/ctrlassist profile put "$stage/couch.toml" --socket "$socket"
    target/debug/ctrlassist profile put "$stage/desk.toml" --socket "$socket"
    # The pads are there once udev is done with them: tried again for
    # as long as both they and the daemon are.
    until target/debug/ctrlassist start couch --socket "$socket" 2> "$stage/start.log"; do
        if ! kill -0 "$daemon" 2> /dev/null || ! kill -0 "$assist" 2> /dev/null; then
            echo "The staged profile can't start:" >&2
            cat "$stage/start.log" >&2
            exit 1
        fi
        sleep 0.2
    done
    if [ "{{ state }}" = "held" ]; then kill "$assist"; fi
    echo "The tray is staged: open its menu, and Ctrl-C here when the pictures are taken."
    # Its own file, so that the tray of the machine's own keeps its
    # switches and the profile it last used.
    target/debug/ctrlassist service tray --socket "$socket" --config "$stage/tray.toml"

# Serve the user guide with live reload at http://localhost:3000
[group('docs')]
docs-serve:
    mdbook-mermaid install docs/book
    mdbook serve docs/book --open

# Rewrite the guide's generated pages from the code they document
[group('docs')]
docs-gen:
    cargo run -q -p ctrlassist-docgen -- {{ generated_docs }}
    @echo "Wrote {{ generated_docs }}/: review and commit."

# Fail if a generated page is stale or a new one isn't committed
[group('docs')]
docs-gen-check: docs-gen
    git diff --exit-code -- {{ generated_docs }}
    test -z "$(git ls-files --others --exclude-standard -- {{ generated_docs }})"

# --- Packaging -----------------------------------------------------------

# The oldest glibc the packaged binaries run on. 2.39 covers Ubuntu 24.04,
# Debian 13, Fedora 40 and everything rolling. It is what the libudev and
# libsystemd of the runners that build the release need for themselves:
# the linker checks theirs as well as ours, and refuses an older target.
# TisVlay's is 2.34, which links neither.
glibc_baseline := "2.39"

# Architecture the packages are for: the host's by default. ARCH=aarch64
# on an x86_64 host cross-builds, which needs that Rust target installed.
package_arch := env("ARCH", arch())
_package_triple := package_arch + "-unknown-linux-gnu"

# Built with the `dist` profile, by zig as the linker, so the binaries
# name the standard ELF interpreter and no glibc symbol newer than the
# baseline. Which crates are built comes from `default-members` in the
# root Cargo.toml. cargo-auditable embeds each binary's dependency list.
[private]
package-build: _i18n-packaged
    cargo auditable zigbuild --profile dist \
        --target {{ _package_triple }}.{{ glibc_baseline }}
    ln -sfn {{ _package_triple }}/dist target/nfpm-dist

# `--no-net` leaves the screenshots' URLs unfetched, so the check gives
# the same answer before a release's tag is pushed as after.
#
# Validate the metainfo a software center reads
[group('package')]
metainfo:
    appstreamcli validate --no-net packaging/freedesktop/io.github.ctrlassist.CtrlAssist.metainfo.xml

# The Flatpak installs the entry with its `Icon=` line naming the app ID,
# by the manifest's sed, so the entry is checked in that form too.
#
# Validate the settings window's desktop entry
[group('package')]
desktop-entry:
    desktop-file-validate packaging/freedesktop/io.github.ctrlassist.CtrlAssist.desktop
    mkdir -p target/desktop-entry
    sed 's|^Icon=.*|Icon=io.github.ctrlassist.CtrlAssist|' packaging/freedesktop/io.github.ctrlassist.CtrlAssist.desktop \
        > target/desktop-entry/io.github.ctrlassist.CtrlAssist.desktop
    desktop-file-validate target/desktop-entry/io.github.ctrlassist.CtrlAssist.desktop

# Built for the host on purpose: the packaged binary targets another
# glibc and may not run here, while what it prints for registration names
# only the shell and the command.
#
# Generate what registers the command's completions with each shell
[group('package')]
completions:
    cargo build --package ctrlassist-cli
    mkdir -p packaging/completions
    COMPLETE=bash target/debug/ctrlassist > packaging/completions/ctrlassist.bash
    COMPLETE=zsh  target/debug/ctrlassist > packaging/completions/ctrlassist.zsh
    COMPLETE=fish target/debug/ctrlassist > packaging/completions/ctrlassist.fish

# Build the .deb
[group('package')]
package-deb: licenses-html completions package-build
    cargo nfpm package -p ctrlassist-cli --no-build --profile dist --target {{ _package_triple }} -f deb

# Build the .rpm
[group('package')]
package-rpm: licenses-html completions package-build
    cargo nfpm package -p ctrlassist-cli --no-build --profile dist --target {{ _package_triple }} -f rpm

# Build the Arch package
[group('package')]
package-archlinux: licenses-html completions package-build
    cargo nfpm package -p ctrlassist-cli --no-build --profile dist --target {{ _package_triple }} -f archlinux

# Build the .deb, the .rpm and the Arch package
[group('package')]
package-all: package-deb package-rpm package-archlinux

appimage_id := "io.github.ctrlassist.CtrlAssist"
appimage_dir := "target/appimage"

# The packages' own binaries as one file: a squashfs image behind the
# AppImage project's runtime, which mounts it. What isn't built here (that
# runtime, the icon, and their licenses' texts) is fetched by digest, as
# packaging/appimage/sources.txt lists it, and kept under target/appimage/.
# Joined here and not by appimagetool, which nixpkgs doesn't have.
#
# Its copy of the desktop entry names the app ID for the icon, as the
# Flatpak's does, and leaves out two lines that hold only where the package
# is installed: `TryExec`, which would hide the entry with no
# `ctrlassist-gui` on the path, and `DBusActivatable`, with no service file
# to start the window by.
#
# SOURCE_DATE_EPOCH (the commit time), which mksquashfs reads, makes the
# same binaries give the same file.
#
# Build the AppImage
[group('package')]
package-appimage: licenses-html package-build
    #!/usr/bin/env bash
    set -euo pipefail
    fetched={{ appimage_dir }}/fetched dir={{ appimage_dir }}/AppDir-{{ package_arch }}
    mkdir -p "$fetched"
    while read -r digest name url; do
        [ "$digest" = "#" ] && continue
        echo "$digest  $fetched/$name" | sha256sum --status -c 2>/dev/null && continue
        curl --fail --silent --show-error --location --output "$fetched/$name" "$url"
        echo "$digest  $fetched/$name" | sha256sum --quiet -c
    done < packaging/appimage/sources.txt

    rm -rf "$dir"
    install -Dm0755 -t "$dir" packaging/appimage/AppRun
    install -Dm0755 -t "$dir/usr/bin" target/nfpm-dist/ctrlassist target/nfpm-dist/ctrlassist-gui
    # The tray's translations, where it looks for them.
    mkdir -p "$dir/usr/share"
    cp -r {{ locale_dir }} "$dir/usr/share/locale"
    entry=$dir/usr/share/applications/{{ appimage_id }}.desktop
    install -Dm0644 -t "$dir/usr/share/applications" packaging/freedesktop/{{ appimage_id }}.desktop
    sed -i -e 's|^Icon=.*|Icon={{ appimage_id }}|' -e '/^TryExec=/d' -e '/^DBusActivatable=/d' "$entry"
    desktop-file-validate "$entry"
    install -Dm0644 -t "$dir/usr/share/metainfo" packaging/freedesktop/{{ appimage_id }}.metainfo.xml
    icon=$dir/usr/share/icons/hicolor/scalable/apps/{{ appimage_id }}.svg
    install -Dm0644 "$fetched/applications-games.svg" "$icon"
    # The format wants the entry and the icon at the top as well.
    ln -s "${entry#"$dir/"}" "${icon#"$dir/"}" "$dir/"
    rsvg-convert --width 256 --height 256 --output "$dir/.DirIcon" "$icon"
    doc=$dir/usr/share/doc/ctrlassist
    install -Dm0644 -t "$doc" LICENSE packaging/licensing/NOTICE \
        packaging/licensing/THIRD-PARTY-LICENSES.html packaging/appimage/NOTICE.appimage \
        "$fetched"/{libfuse.LGPL2.txt,musl.COPYRIGHT,breeze-icons.COPYING-ICONS} \
        "$fetched"/{squashfuse,zstd,zlib,mimalloc}.LICENSE
    install -m0644 "$fetched/runtime.LICENSE" "$doc/appimage-runtime.LICENSE"

    version=$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[] | select(.name == "ctrlassist-cli").version')
    out=target/{{ _package_triple }}/dist/ctrlassist-$version-{{ package_arch }}.AppImage
    rm -f "$out" "$dir.squashfs"
    SOURCE_DATE_EPOCH=$(git log -1 --format=%ct) mksquashfs "$dir" "$dir.squashfs" \
        -comp zstd -all-root -no-xattrs -no-progress -quiet
    cat "$fetched/runtime-{{ package_arch }}" "$dir.squashfs" > "$out"
    chmod 755 "$out"
    echo "$out"

# For the host's architecture, unpacked and not mounted, so with no FUSE.
#
# Run the built AppImage as far as saying its release and finding no daemon
[group('package')]
appimage-try:
    #!/usr/bin/env bash
    set -euo pipefail
    version=$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[] | select(.name == "ctrlassist-cli").version')
    app=target/{{ _package_triple }}/dist/ctrlassist-$version-{{ package_arch }}.AppImage
    socket=$(mktemp -d)/none.sock
    "$app" --appimage-extract-and-run --version | grep -F "$version"
    # Which ends with status 1 where there is none.
    { "$app" --appimage-extract-and-run --socket "$socket" status --json || true; } | grep -F '"alive":false'

# What each container is asked after installing its package: the command
# runs on that distribution's glibc and finds its libraries, says there is
# no daemon, and completes its own words; the hiding service runs and
# refuses what isn't a pad; the window's binary runs as far as saying its
# release, which needs fontconfig, which it links, and not the libraries
# it loads at run time to draw with; and everything the package ships is
# in place.
_package_checks := '''
    set -eu
    ctrlassist --version
    ctrlassist status --json 2>/dev/null | grep -q '"alive":false'
    COMPLETE=fish ctrlassist -- ctrlassist pro | grep -q profile
    ctrlassist-hider check /dev/null | grep -q refused
    ctrlassist-gui --version
    for file in \
        /usr/share/applications/io.github.ctrlassist.CtrlAssist.desktop \
        /usr/share/metainfo/io.github.ctrlassist.CtrlAssist.metainfo.xml \
        /usr/share/dbus-1/services/io.github.ctrlassist.CtrlAssist.service \
        /usr/share/dbus-1/services/io.github.ctrlassist.CtrlAssist.Daemon.service \
        /usr/share/dbus-1/services/io.github.ctrlassist.CtrlAssist.Tray.service \
        /usr/lib/systemd/system/ctrlassist-hider.socket \
        /usr/lib/systemd/system/ctrlassist-hider.service \
        /usr/lib/systemd/user/ctrlassist-daemon.service \
        /usr/lib/systemd/user/ctrlassist-tray.service \
        /usr/lib/systemd/system/user@.service.d/10-ctrlassist.conf \
        /usr/lib/udev/rules.d/70-ctrlassist.rules \
        /usr/lib/udev/rules.d/72-ctrlassist-hide.rules \
        /usr/lib/sysusers.d/ctrlassist.conf \
        /usr/lib/modules-load.d/ctrlassist.conf \
        /usr/share/bash-completion/completions/ctrlassist \
        /usr/share/zsh/site-functions/_ctrlassist \
        /usr/share/fish/vendor_completions.d/ctrlassist.fish \
        /usr/share/doc/ctrlassist/NOTICE \
        /usr/share/doc/ctrlassist/THIRD-PARTY-LICENSES.html
    do test -s "$file" || { echo "missing: $file"; exit 1; }; done
    echo "installed and working"
'''

# What each container is asked of the AppImage, beside the package whose
# dependencies are the libraries it needs. A container has no FUSE, so it
# is unpacked and run from there, as it is on a machine without; the window
# runs as far as saying its release.
_appimage_checks := '''
    set -eu
    app=$(echo /dist/ctrlassist-"$version"-*.AppImage)
    "$app" --appimage-extract-and-run --version | grep -qF "$version"
    "$app" --appimage-extract-and-run status --json 2>/dev/null | grep -q '"alive":false'
    cd "$(mktemp -d)"
    "$app" --appimage-extract >/dev/null
    squashfs-root/AppRun --version | grep -qF "$version"
    squashfs-root/usr/bin/ctrlassist-gui --version | grep -qF "$version"
    for file in .DirIcon io.github.ctrlassist.CtrlAssist.desktop io.github.ctrlassist.CtrlAssist.svg \
        usr/share/doc/ctrlassist/NOTICE.appimage usr/share/doc/ctrlassist/THIRD-PARTY-LICENSES.html
    do test -s "squashfs-root/$file" || { echo "missing from the AppImage: $file"; exit 1; }; done
    echo "the AppImage works"
'''

# Needs docker. Each package is installed by its distribution's own
# package manager, which also resolves the libraries it declares, in a
# container that has never seen the build. Ubuntu 24.04 is the oldest
# glibc the baseline covers. The containers have no systemd, so the units
# are checked for being there, not for starting: the NixOS VM check starts
# them.
#
# openSUSE Tumbleweed takes none of the packages and has the AppImage
# alone, with the libraries any desktop there has.
#
# Install each package in a clean container of its distribution and try it
[group('package')]
package-test: package-all package-appimage
    #!/usr/bin/env bash
    set -euo pipefail
    dist=target/{{ _package_triple }}/dist
    # An earlier release's packages may still be beside this one's.
    version=$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[] | select(.name == "ctrlassist-cli").version')
    logs=$(mktemp -d)
    trap 'rm -rf "$logs"' EXIT
    # Side by side, each with a log of its own, shown once it is done.
    declare -A running
    try() {
        local image=$1 install=$2 checks=$3
        docker run --rm -e version="$version" -v "$PWD/$dist:/dist:ro" "$image" sh -c "$install && $checks" \
            >"$logs/${image//[:\/]/-}" 2>&1 &
        running[$image]=$!
    }
    appimage={{ quote(_appimage_checks) }}
    checks={{ quote(_package_checks) }}$appimage
    try debian:13 'apt-get update -qq && apt-get install -y -qq /dist/ctrlassist_"$version"-*.deb >/dev/null' "$checks"
    # Ubuntu's image tells dpkg to leave out /usr/share/doc; a real
    # install doesn't, so that is lifted before installing.
    try ubuntu:24.04 'rm -f /etc/dpkg/dpkg.cfg.d/excludes && apt-get update -qq && apt-get install -y -qq /dist/ctrlassist_"$version"-*.deb >/dev/null' "$checks"
    try fedora:latest 'dnf install -y -q /dist/ctrlassist-"$version"-*.rpm >/dev/null' "$checks"
    # Arch's image does the same through pacman's NoExtract, and comes
    # with no package database, which the window's libraries are
    # resolved from.
    try archlinux:latest "sed -i '/^NoExtract/d' /etc/pacman.conf && pacman -Sy --noconfirm >/dev/null && pacman -U --noconfirm /dist/ctrlassist-$version-*.pkg.tar.zst >/dev/null" "$checks"
    try opensuse/tumbleweed:latest 'zypper --quiet --non-interactive install libudev1 libsystemd0 fontconfig >/dev/null' "$appimage"
    status=0
    for image in "${!running[@]}"; do
        wait "${running[$image]}" && ended=passed || { ended=failed; status=1; }
        echo "--- $image: $ended"
        cat "$logs/${image//[:\/]/-}"
    done
    exit "$status"

# The Flatpak: the window, the daemon, the tray and the command as one
# app, from packaging/flatpak/. Everything it makes is under
# target/flatpak/. The runtime, the Sdk and its Rust extension are
# installed from Flathub into the user's own Flatpak installation, some
# gigabytes the first time: the one thing here the dev shell doesn't
# carry (docs/build.md).
flatpak_id := "io.github.ctrlassist.CtrlAssist"
flatpak_dir := "target/flatpak"
flatpak_bundle := flatpak_dir / "ctrlassist-" + arch() + ".flatpak"

# The build has no network, so every crate in Cargo.lock becomes a source
# the manifest names, the evdev fork's commit among them. The file isn't
# kept in the repository: it follows the lockfile.
#
# Write the Flatpak build's list of crate sources from Cargo.lock
[group('package')]
flatpak-sources:
    mkdir -p {{ flatpak_dir }}
    flatpak-cargo-generator Cargo.lock -o {{ flatpak_dir }}/cargo-sources.json

# The license bundle is written first, since the build can't write it
# and the manifest refuses to go on without it. `--disable-rofiles-fuse`:
# the dev shell's fusermount isn't setuid, and the build doesn't need
# the cache it guards.
#
# Build the Flatpak into a local repository
[group('package')]
flatpak-build: licenses-html flatpak-sources
    flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
    flatpak-builder --user --install-deps-from=flathub --disable-rofiles-fuse --force-clean \
        --state-dir={{ flatpak_dir }}/state --repo={{ flatpak_dir }}/repo \
        {{ flatpak_dir }}/app packaging/flatpak/{{ flatpak_id }}.yml

# The one file a release carries, there under the release's version.
# `flatpak install --user` takes it, and finds the runtime at Flathub by
# the address written into it.
#
# Write the Flatpak as a bundle, one file to install
[group('package')]
flatpak-bundle: flatpak-build
    flatpak build-bundle --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
        {{ flatpak_dir }}/repo {{ flatpak_bundle }} {{ flatpak_id }}
    @echo "{{ flatpak_bundle }}"

sbom_dir := "target/sbom"

# CycloneDX 1.5 JSON, with licenses and checksums, written to target/sbom/
# as <binary>-<version>-<arch>.cdx.json; the release attaches them. Each
# is limited to its binary's target and default features, as the release
# build is. cargo-cyclonedx works from cargo metadata, not the build, so
# `just sbom-check` compares them with the built binaries. It writes one
# file per workspace binary next to each crate's Cargo.toml, so the recipe
# keeps the shipped three and deletes the rest. SOURCE_DATE_EPOCH (the
# commit time) makes reruns identical, but it also makes cargo-cyclonedx
# leave out the serial number, which actions/attest requires of a
# CycloneDX SBOM. So each gets a name-based UUID (v5) for its commit,
# binary and architecture: the same build reruns to the same serial, and
# any other build gets a new one. TisVlay's recipe.
#
# Write one SBOM per shipped binary
[group('package')]
sbom:
    #!/usr/bin/env bash
    set -euo pipefail
    rm -rf {{ sbom_dir }} && mkdir -p {{ sbom_dir }}
    SOURCE_DATE_EPOCH=$(git log -1 --format=%ct) cargo cyclonedx --quiet \
        --describe binaries --target {{ _package_triple }} \
        --format json --spec-version 1.5
    commit=$(git rev-parse HEAD)
    for shipped in ctrlassist-cli/ctrlassist ctrlassist-hider/ctrlassist-hider ctrlassist-gui-app/ctrlassist-gui; do
        crate=${shipped%/*} bin=${shipped#*/}
        generated=crates/$crate/${bin}_bin.cdx.json
        version=$(jq -r .metadata.component.version "$generated")
        serial=$(uuidgen --sha1 --namespace @url \
            --name "https://github.com/CtrlAssist/CtrlAssist/commit/$commit#$bin-{{ package_arch }}")
        jq --arg serial "urn:uuid:$serial" '.serialNumber = $serial' "$generated" \
            > "{{ sbom_dir }}/$bin-$version-{{ package_arch }}.cdx.json"
    done
    rm -f crates/*/*_bin.cdx.json
    ls {{ sbom_dir }}

# Run after `just package-all`. The root crate is the one expected
# difference: the SBOM describes it as the binary itself, in
# metadata.component, so it's left out of the comparison.
#
# Fail if an SBOM lists different crates than its release binary embeds
[group('package')]
sbom-check: sbom
    #!/usr/bin/env bash
    set -euo pipefail
    status=0
    for sbom in {{ sbom_dir }}/*.cdx.json; do
        bin=$(jq -r .metadata.component.name "$sbom")
        binary=target/nfpm-dist/$bin
        [ -f "$binary" ] || { echo "$binary is missing: run \`just package-all\` first" >&2; exit 1; }
        listed=$(jq -r '.components[] | "\(.name)@\(.version)"' "$sbom" | sort -u)
        embedded=$(rust-audit-info "$binary" | jq -r '.packages[] | select(.root != true) | "\(.name)@\(.version)"' | sort -u)
        if diff -u --label "$sbom" --label "$binary (embedded)" <(echo "$listed") <(echo "$embedded"); then
            echo "$bin: $(wc -l <<< "$listed") crates, SBOM and binary agree"
        else
            status=1
        fi
    done
    exit "$status"

# For the tag ref that built them (refs/tags/vX.Y.Z), it checks:
#   - the checksums, when checksums-sha256.txt is there;
#   - provenance for every package, the AppImage and the binaries unpacked
#     from them (what an installed system has), and each binary's SBOM
#     attestation, the hiding service's not being the AppImage's,
#     both looked up on GitHub and checked from the release's Sigstore
#     bundles alone;
#   - that each SBOM asset is the SBOM that was signed;
#   - provenance for the Flatpak bundle, the same two ways. It has no
#     SBOM, and is not unpacked.
# release.yml runs it before it creates the draft, and `just
# verify-release` runs it on the draft. The signer path is also in
# build-packages.yml's header; keep the two in step. TisVlay's recipe.
#
# Verify a release's assets in <dir> the way a user would
[group('package')]
verify-assets dir ref:
    #!/usr/bin/env bash
    set -euo pipefail
    shopt -s failglob
    signer=CtrlAssist/CtrlAssist/.github/workflows/build-packages.yml
    identity=(--repo CtrlAssist/CtrlAssist --signer-workflow "$signer" --source-ref "{{ ref }}" --deny-self-hosted-runners)
    sbom_type=https://cyclonedx.org/bom
    cd "{{ dir }}"
    if [ -f checksums-sha256.txt ]; then
        sha256sum --quiet -c checksums-sha256.txt
        echo "checksums-sha256.txt: OK"
    fi
    version=$(jq -r .metadata.component.version ctrlassist-hider-*-x86_64.cdx.json)
    work=$(mktemp -d)
    trap 'rm -rf "$work"' EXIT
    # An architecture's three packages must carry identical binaries: unpack
    # them all, and keep one copy per architecture to verify.
    for pkg in ctrlassist_*.deb ctrlassist-*.rpm ctrlassist-*.pkg.tar.zst; do
        case $pkg in
            *_amd64.deb | *.x86_64.rpm | *-x86_64.pkg.tar.zst) arch=x86_64 ;;
            *_arm64.deb | *.aarch64.rpm | *-aarch64.pkg.tar.zst) arch=aarch64 ;;
            *) echo "$pkg: unknown architecture" >&2; exit 1 ;;
        esac
        root=$work/unpacked/$pkg
        mkdir -p "$root" "$work/$arch"
        # rpm members are absolute; bsdtar strips the leading `/` and says so.
        case $pkg in
            *.deb) bsdtar -xOf "$pkg" 'data.tar*' | bsdtar -xf - -C "$root" ;;
            *) if ! err=$(bsdtar -xf "$pkg" -C "$root" 2>&1); then echo "$err" >&2; exit 1; fi ;;
        esac
        for bin in ctrlassist ctrlassist-hider ctrlassist-gui; do
            if [ ! -f "$work/$arch/$bin" ]; then
                cp "$root/usr/bin/$bin" "$work/$arch/$bin"
            elif ! cmp -s "$root/usr/bin/$bin" "$work/$arch/$bin"; then
                echo "$pkg: its $bin differs from the other $arch packages'" >&2
                exit 1
            fi
        done
    done
    # And its AppImage the same ones, without the hiding service. The image
    # is behind the runtime, which ends with its ELF section headers: their
    # offset, and the size and number of them, are at 40, 58 and 60.
    for arch in x86_64 aarch64; do
        app=ctrlassist-$version-$arch.AppImage
        at() { od -An -v -j "$1" -N "$2" -t "u$2" "$app" | tr -d ' '; }
        unsquashfs -quiet -no-progress -no-xattrs -offset $(($(at 40 8) + $(at 58 2) * $(at 60 2))) \
            -dest "$work/unpacked/$app" "$app" usr/bin
        for bin in ctrlassist ctrlassist-gui; do
            if ! cmp -s "$work/unpacked/$app/usr/bin/$bin" "$work/$arch/$bin"; then
                echo "$app: its $bin differs from the $arch packages'" >&2
                exit 1
            fi
        done
    done
    for arch in x86_64 aarch64; do
        deb_arch=$([ "$arch" = x86_64 ] && echo amd64 || echo arm64)
        packages=(ctrlassist_*_"$deb_arch".deb ctrlassist-*."$arch".rpm ctrlassist-*-"$arch".pkg.tar.zst)
        appimage=ctrlassist-$version-$arch.AppImage
        provenance=ctrlassist-$version-$arch.provenance.sigstore.json
        for subject in "${packages[@]}" "$appimage" "$work/$arch/ctrlassist" "$work/$arch/ctrlassist-hider" "$work/$arch/ctrlassist-gui"; do
            gh attestation verify "$subject" "${identity[@]}" > /dev/null
            gh attestation verify "$subject" "${identity[@]}" --bundle "$provenance" > /dev/null
            echo "${subject#"$work"/}: provenance OK"
        done
        for bin in ctrlassist ctrlassist-hider ctrlassist-gui; do
            sbom=$bin-$version-$arch.cdx.json
            bundle=$bin-$version-$arch.cdx.sigstore.json
            subjects=("$work/$arch/$bin" "${packages[@]}")
            if [ "$bin" != ctrlassist-hider ]; then subjects+=("$appimage"); fi
            for subject in "${subjects[@]}"; do
                gh attestation verify "$subject" "${identity[@]}" --predicate-type "$sbom_type" > /dev/null
                gh attestation verify "$subject" "${identity[@]}" --predicate-type "$sbom_type" --bundle "$bundle" > /dev/null
            done
            signed=$(gh attestation verify "$work/$arch/$bin" "${identity[@]}" --predicate-type "$sbom_type" \
                --bundle "$bundle" --format json --jq '.[0].verificationResult.statement.predicate')
            if ! diff -q <(jq -S . <<< "$signed") <(jq -S . "$sbom") > /dev/null; then
                echo "$sbom differs from the SBOM signed in $bundle" >&2
                exit 1
            fi
            echo "$arch/$bin: SBOM OK, for it and what ships it; $sbom is the signed one"
        done
    done
    flatpak=ctrlassist-$version-x86_64.flatpak
    gh attestation verify "$flatpak" "${identity[@]}" > /dev/null
    gh attestation verify "$flatpak" "${identity[@]}" --bundle "$flatpak.sigstore.json" > /dev/null
    echo "$flatpak: provenance OK"

# It downloads into target/verify/<tag>/ (a draft too, with your gh
# login), runs `just verify-assets` on that, and runs the cosign check
# that needs no GitHub account. Once the release is published it also
# checks GitHub's release attestation, which immutable releases only
# create on publishing.
#
# Download a release's assets and verify them
[group('package')]
verify-release tag:
    #!/usr/bin/env bash
    set -euo pipefail
    repo=CtrlAssist/CtrlAssist
    dir=target/verify/{{ tag }}
    rm -rf "$dir" && mkdir -p "$dir"
    gh release download "{{ tag }}" --repo "$repo" --dir "$dir"
    just verify-assets "$dir" "refs/tags/{{ tag }}"
    version=$(jq -r .metadata.component.version "$dir"/ctrlassist-hider-*-x86_64.cdx.json)
    cosign verify-blob-attestation \
        --bundle "$dir/ctrlassist-$version-x86_64.provenance.sigstore.json" \
        --certificate-identity "https://github.com/$repo/.github/workflows/build-packages.yml@refs/tags/{{ tag }}" \
        --certificate-oidc-issuer https://token.actions.githubusercontent.com \
        --type https://slsa.dev/provenance/v1 \
        "$dir/ctrlassist_$version-1_amd64.deb"
    if [ "$(gh release view "{{ tag }}" --repo "$repo" --json isDraft --jq .isDraft)" = true ]; then
        echo "{{ tag }} is a draft: rerun once it's published, to check GitHub's release attestation too."
    else
        gh release verify "{{ tag }}" --repo "$repo"
        for asset in "$dir"/*; do
            gh release verify-asset "{{ tag }}" "$asset" --repo "$repo" > /dev/null
        done
        echo "release attestation: OK for every asset"
    fi

# release-plz picks the version from the commit history and writes the
# CHANGELOGs; the guide's generated pages follow, the release version
# among them.
#
# Bump the version and CHANGELOGs for a release
[group('package')]
release-bump: && docs-gen
    release-plz update --config .config/release-plz.toml

# --- Maintenance ---------------------------------------------------------

controller_db := "crates/ctrlassist-device/data"
controller_db_repo := "https://github.com/mdqinc/SDL_GameControllerDB"

# Only the Linux entries are kept, under a header naming the commit. Review
# the diff before committing: every line is input to the daemon.
#
# Refresh the pinned controller database snapshot from upstream
[group('maintain')]
update-controller-db:
    #!/usr/bin/env bash
    set -euo pipefail
    sha=$(git ls-remote {{ controller_db_repo }} HEAD | cut -f1)
    raw="https://raw.githubusercontent.com/mdqinc/SDL_GameControllerDB/$sha"
    curl -fsS "$raw/LICENSE" -o {{ controller_db }}/LICENSE-gamecontrollerdb
    {
        echo "# SDL_GameControllerDB, Linux entries only."
        echo "# Source: {{ controller_db_repo }}"
        echo "# Commit: $sha"
        echo "# License: zlib; see LICENSE-gamecontrollerdb beside this file."
        echo "# Refreshed by \`just update-controller-db\`; not edited by hand."
        curl -fsS "$raw/gamecontrollerdb.txt" | grep "platform:Linux"
    } > {{ controller_db }}/gamecontrollerdb.txt
    git diff --stat -- {{ controller_db }}

# --- Hardware -----------------------------------------------------------

# Checks on real pads, which no virtual machine has. The service runs from
# the build tree on a socket of its own, beside any installed one.

hider_dev_dir := "/run/ctrlassist-dev"
hider_dev_socket := hider_dev_dir / "hider.sock"

# The service runs as its own user, ctrlassist-hider, as installed, and
# hides pads through the installed udev rule, which names its marker
# directory: so the machine needs this tree's rule and user installed (on
# NixOS, the module from this tree; docs/testing.md says how to check).
# The installed service shares that directory and empties it as it starts
# and as it stops, so the recipe refuses while its socket or service is
# active, and says how to stop it. It doesn't stop it itself: that would
# show again whatever the installed service has hidden for a running
# daemon, and starting it again would rest on the recipe ending cleanly,
# where a closed terminal would leave the machine without its service and
# nothing to say so. The binary is copied out of the build tree, which the
# service's user may not be able to read. Asks for sudo. Leave it running
# and use `just hide-pad` in another terminal; Ctrl-C stops it, and
# whatever it hid is then shown again, as the unit's ExecStopPost does.
#
# Run the hiding service from the build tree, as its own user
[group('hardware')]
hider-dev:
    #!/usr/bin/env bash
    set -euo pipefail
    rule=72-ctrlassist-hide.rules
    if ! getent passwd ctrlassist-hider >/dev/null || ! getent group ctrlassist-hider >/dev/null \
        || ! [[ -e /etc/udev/rules.d/$rule || -e /usr/lib/udev/rules.d/$rule ]]; then
        echo "The ctrlassist-hider user and group and the udev rule $rule must be installed" >&2
        echo "from this tree first: its package, or on NixOS its module. docs/testing.md has how." >&2
        exit 1
    fi
    if systemctl is-active --quiet ctrlassist-hider.socket ctrlassist-hider.service; then
        echo "The installed hiding service is active. It shares /run/ctrlassist/hide with this one" >&2
        echo "and empties it as it starts and as it stops. Stop it first, which shows again" >&2
        echo "whatever it has hidden, and start its socket again when done:" >&2
        echo "  sudo systemctl stop ctrlassist-hider.socket ctrlassist-hider.service" >&2
        echo "  sudo systemctl start ctrlassist-hider.socket" >&2
        exit 1
    fi
    cargo build --quiet --package ctrlassist-hider
    sudo install -d -o ctrlassist-hider -g ctrlassist-hider -m 0755 {{ hider_dev_dir }}
    sudo install -d -o ctrlassist-hider -g ctrlassist-hider -m 0700 /run/ctrlassist/hide
    sudo install -o root -g root -m 0755 target/debug/ctrlassist-hider {{ hider_dev_dir }}/ctrlassist-hider
    as_service=(sudo -u ctrlassist-hider -g ctrlassist-hider {{ hider_dev_dir }}/ctrlassist-hider)
    # Ctrl-C ends the service, not this script, which then reconciles.
    trap : INT
    "${as_service[@]}" --listen {{ hider_dev_socket }} || true
    "${as_service[@]}" reconcile

# Pass the pad's event node, such as /dev/input/event30;
# `ctrlassist-hider check <node>` says what the service makes of one.
# Ctrl-C closes the connection, which restores the pad.
#
# Hide a real pad through `just hider-dev` and hold it hidden
[group('hardware')]
hide-pad node:
    cargo build --quiet --package ctrlassist-test
    target/debug/ctrlassist-fixture hide {{ node }} --socket {{ hider_dev_socket }} --control target/hide-pad

# Two fake pads through the input thread's mux to a virtual pad, at 1,000
# events a second each. Compare with the table in docs/architecture.md,
# whose numbers were taken with `--release`; the bench builds with the
# `dist` profile, as the packages are, so that it times what ships.
#
# Time the input path, idle and with every CPU busy
[group('hardware')]
bench seconds="10":
    cargo build --quiet --profile dist --package ctrlassist-test
    target/dist/ctrlassist-bench --seconds {{ seconds }}
    target/dist/ctrlassist-bench --seconds {{ seconds }} --load "$(nproc)"

# The same with two fake DualSenses read for motion as well, each report
# a new reading, into a virtual DualSense, at the 250 reports a second a
# DualSense sends over USB. It opens the fake pads' raw nodes, which a
# seat's user is given where a PlayStation pad's is.
#
# Time the input path with motion, idle and with every CPU busy
[group('hardware')]
bench-motion seconds="10":
    cargo build --quiet --profile dist --package ctrlassist-test
    target/dist/ctrlassist-bench --seconds {{ seconds }} --rate 250 --motion
    target/dist/ctrlassist-bench --seconds {{ seconds }} --rate 250 --motion --load "$(nproc)"

# The same as `bench` with both pads and the virtual pad watched, as while
# a client draws all three: what leaving each state for a look costs the
# path.
#
# Time the input path with its pads watched, idle and with every CPU busy
[group('hardware')]
bench-watched seconds="10":
    cargo build --quiet --profile dist --package ctrlassist-test
    target/dist/ctrlassist-bench --seconds {{ seconds }} --watched
    target/dist/ctrlassist-bench --seconds {{ seconds }} --watched --load "$(nproc)"

# The same measurement with the input thread inside a daemon, which the
# bench runs as a child with a profile over its two fake pads: what the
# control plane beside the input thread costs it.
#
# Time the input path through the daemon, idle and with every CPU busy
[group('hardware')]
bench-daemon seconds="10":
    cargo build --quiet --profile dist --package ctrlassist-test --package ctrlassist-cli
    target/dist/ctrlassist-bench --seconds {{ seconds }} --daemon target/dist/ctrlassist
    target/dist/ctrlassist-bench --seconds {{ seconds }} --daemon target/dist/ctrlassist --load "$(nproc)"

# Pass the pad's event node, and `--xbox` for the Xbox identity. Needs
# uinput, which the packaged udev rule or Steam's own gives the seat user.
# Ctrl-C removes the virtual pad.
#
# Put a virtual pad in front of a real pad
[group('hardware')]
forward-pad node *flags:
    cargo build --quiet --package ctrlassist-test
    target/debug/ctrlassist-fixture forward {{ node }} {{ flags }}
