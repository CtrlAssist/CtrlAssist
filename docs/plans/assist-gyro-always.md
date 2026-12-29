# The assist's motion, always

## State

Built, on 2026-12-28: the core, the profile format, the form's choice and the docs. Held open for the look on a real pad under Owed.

## Goal

A profile can give a game the assist's motion sensors for as long as it runs, with no button held. Today the motion is the primary's unless the assist holds the Gyro button, so an assist who does all the aiming, for a player who can't tilt their pad, holds a button the whole session. The full form can only imitate it by listing the assist first among a mux's inputs, which also changes who wins in priority.

## Decided

Each on 2026-12-28, by the maintainer.

1. **A profile writes `assist-gyro = "always"`.** It reads as a sentence with its key, and sits beside `none` and the buttons' names without looking like a button. No new key: two keys could contradict each other.
2. **The interfaces show it as "Assist only",** second in the Gyro field, after "Primary only" and ahead of the buttons under "Assist holds". The words are Rumble's and the audio's for the same thing. The window, the tray, the terminal interface and the WebUI draw the field from the protocol crate's form, so the one choice reaches all four.
3. **The capacitive touches follow the motion, as they do today.** With the motion always the assist's, a primary's thumb on a stick or hand on a grip never reaches the game. No new case.
4. **The full form's `gyro` may leave `button` out:** `gyro = { input = "assist" }` is that input's motion always. A mux that selects an input refuses it as it refuses a button, and so does the toggle preset: the motion follows the input selected.
5. **In the core, the hand-over is a type of its own,** an input and a button that may be absent, in place of the switch's type it borrowed, whose input may be absent and whose button may not.
6. **It goes into 0.6.0,** ahead of the tag. Nothing an accepted profile says changes meaning.

## Steps

1. The core: the mux's `gyro` as its own type with an optional button; with none, its input carries the motion at every step and no button is consumed. Verified by scenario tests: the assist's motion with nothing held, the touches following it, every button of both inputs still reaching the game, and a bad input refused.
2. The protocol: `gyro.button` optional, `assist-gyro = "always"`, the form's choice. Verified by the profile tests (the preset's mux, toggle's refusal, the full form) and the form's.
3. The templates (`just i18n-extract`), the user guide's Gyro section and configuration page, the architecture's motion paragraph, the release notes draft; then this plan retires.

## Owed

- A look on a real pad with motion sensors: a DualSense as the assist, "Assist only" chosen, and a game or `evtest` on the virtual pad's motion node turning with the assist's and not the primary's.

## Deviations

- **The templates didn't change.** A form's labels are the protocol crate's own words and no gettext messages, so `just i18n-extract` wrote the same files.
- **The plan stays after the build,** where its steps had it retire, for the look it owes on a real pad.
- **The check that a node's button isn't one a named switch takes** reads a gyro only when it names a button: with none it takes nothing from its input.
