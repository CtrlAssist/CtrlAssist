# Contextual help (GUI)

The settings window's help: an "i" **toggletip** after a group's title or at the end of a row, for what a group or a control is about, and **hover tips** on icon-only buttons, links and chips. All of it is drawn by one overlay at the window's root, not by Slint's built-in `Tooltip`. It is TisVlay's, copied whole with the window (TisVlay `docs/gui/contextual-help.md`); what was found there about Slint is kept as TisVlay found it, and where the "i"s sit is CtrlAssist's own.

## Model (KDE HIG)

KDE ranks help as: inline helper text, then an **"i" `ContextualHelpButton`** (a click or tap toggletip, used all over Plasma's settings), then a hover tooltip as a last resort: *"don't put truly important text in a hover tooltip"*, which a touch screen or a remote can't reach. So a short essential sits inline (a Settings row's line under its label, the sentence beside Identify), what is longer goes behind an "i", and a hover tip only names what an icon does. A **toggletip** is shown by a click and stays; a **tooltip** is shown by hover or focus and goes.

## Where the "i"s are

One on a group's title says what the group is about, and one at the end of a row says what that row's control does. A pane's header chips have no room to explain themselves and nothing a remote could reach, so the first group's "i" says what each chip means.

| Pane | Groups with an "i" | Rows with an "i" |
|---|---|---|
| Pads | STATUS, LIVE, PROFILES, INFO | Visibility |
| Profiles | STATUS, INPUTS, OUTPUTS, PRESET, and AUDIO where a profile has audio to choose | Managed, Has control (a row for each choice a running profile has) |
| Settings | NOTIFY ME WHEN, COUCH MODE | |
| About | COMPONENTS | |

A row of a profile's INPUTS, OUTPUTS and PRESET cards has no "i" of its own: its card's says it, and Menu on the row shows the card's (the row names the title's row as its `section-row`, and passes the request on). Each card's title is a row of its own for that, so one card's "i" doesn't answer for another's. A row with a sentence beside it or under its label (Identify, each Settings row) has none either, and neither has About's LICENSE or a profile written by hand, whose card says in a sentence what it is. The controls are the source of truth: grep `help:` and `tip:` in `ui/`.

An "i"'s text is written for someone who has never seen the project, in the user guide's words: "controller" and "virtual controller", with the window's own labels where it names one (the Pads page, Pad ID). The labels, the tips and the sentences beside a control say "pad", as the rest of the window does.

## How it is built

The bubble can't be a child of its trigger: a detail lives in a clipping `ScrollView`, and the bubble is placed against the window's or the scroll view's bounds. So it is drawn **once at the window's root**, fed by a global.

### The `Help` global (`ui/globals/help.slint`)

It holds the one request that is active: `text`, `anchor` (in the window's coordinates), `clip` (the viewport of the scroll view it came from), `owner`, `pinned`, and whether the pointer is over the requester or the bubble (`requester-hovered`, `bubble-hovered`). `shown = text != "" && (pinned || requester-hovered || bubble-hovered)`: KDE's two sources, a click's latch ORed with a passing hover, so a click never closes what a hover opened. `begin-request()` resets a request's state (and bumps `reposition-tick`, so a bubble inside a scroll view is clipped again when one pin hands over to another); `hover-open`, `hover-close`, `toggle` and `dismiss` change it; `set-clip-if-inside()` confines the bubble to a scroll view only when the anchor is inside it. `menu-toggle(row)` is the keyboard's way in: it records the row (`menu-row`) and bumps `menu-tick`, and the "i" whose `nav-row` is that row toggles its pin, so Menu works from any stop of the row without moving focus ([remote-navigation.md](remote-navigation.md)).

### `HelpOverlay` (once, in `main.slint`)

It fills the window and places `HelpBubble` centered over the anchor, below it where there is no room above, held inside the clip region (the scroll view's viewport when set, the window otherwise), so an anchor that scrolled away pins the bubble to the scroll edge and not over the header or the sidebar. There is **no scrim**: a Slint `TouchArea` can't catch clicks while letting hover through, so the overlay takes pointer events only on the bubble itself and the rest of the window stays live.

### `HelpBubble`

Its width shrinks to fit: `min(col.preferred-width, max)`. Slint reports a word-wrapped `Text`'s `preferred-width` as its width unwrapped, so the box hugs its widest line and wraps only at the cap.

### `HelpScrollView`

A `ScrollView` for a pane's scrollable body: it pins `content-width`, bumps `reposition-tick` as it scrolls, and pushes its viewport, once laid out, to `Help` (`push-clip()`, `set-clip-if-inside`), so a bubble anchored inside it stays in the viewport. It also keeps `Design.scroll-margin` around the stop that just took keyboard focus (`Nav.reveal`). The Pads and Profiles details, the Settings pane and the About pane use it.

### Triggers

A shared **`HelpTrigger`** carries the id, the live anchor, the re-push on a reposition, and the hover `Timer` with `set-hover(bool)`. Every host embeds it, so giving a control help is one line.

- **`ContextualHelpButton`** (`ui/widgets.slint`) is the "i" glyph (`Icons.info`, the theme's `help-contextual` with fallbacks), a `Focusable` stop of its row, the last one. A click, Return or Space pins its help, and again unpins it; Menu on any stop of the row does the same through `Help.menu-toggle`; the pointer resting on it (`Design.dwell`) opens it for as long as it stays. Its `accessible-description` carries the text, so a screen reader's user hears what a hover would show.
- **`Group`** and the Profiles pane's `Card` take `help` and put a `ContextualHelpButton` after their title, in a row of its own for the keys. `FormRow` takes `help` and puts one at the row's end, a stop of that row.
- **`tip`** on `IconBtn`, `UriBtn` and `Chip`, and on the hosts made for one place (the sidebar's Reload and its running profiles, the Profiles list's "+", About's brand). An icon-only button also shows its tip when keyboard focus rests on it (`set-hover` follows `focused`), which is all a remote's user gets to explain a glyph. Each drops its tip on a click and on becoming unusable: a trigger that is destroyed or disabled never says the pointer left, which would strand the bubble over a dead control.

### Dismissal: the row, Escape, and a click away

A pinned bubble follows its row. The "i" watches `Nav.focus-row` and dismisses when focus leaves the row it was pinned from, to another row, the list or the sidebar; moving along the row, from the "i" back to the control, keeps it. It also goes on **Escape** (on the "i" itself, and the shell's Escape chain closes any bubble before it does anything else), on a **second click or Return**, and when **another "i" pins**. A click on **empty background** dismisses too: `nav-scope` keeps `focus-on-click`, so the click focuses it and moves `focus-row` off the row. Changing panes dismisses as well (`changed active-pane`), since the button that owns the bubble is gone and can't.

### Following the anchor as the window scrolls or resizes

The anchor can't be watched directly: a `changed anchor` handler would read `absolute-position` during layout and panic on the layout cache. So the scroll view (`changed viewport-y`) and the window (`changed width`, `changed height`) bump `Help.reposition-tick`, which is no geometry, and the owning trigger reads its `absolute-position` in that tick's handler, after layout, and pushes the anchor again.

## Translations

Every `help:` and `tip:` string is `@tr(…)`, with a value put in as `@tr("Open {}", profile.name)`: the template is translated and the name isn't. They are in the template with the rest ([i18n.md](../i18n.md)).

## Why an overlay of its own

Slint's `Tooltip` and `PopupWindow` both fail an anchored, wrapped bubble that a click keeps open: the tooltip jitters with the pointer and doesn't wrap, and a popup takes focus and clips at its parent. TisVlay evaluated both and built this instead.

## Tests

`crates/ctrlassist-gui-app/tests/it/contextual_help.rs`: every "i" the table above lists is in the tree with its text as its description; a click pins and a second unpins; Return on an "i" pins until focus leaves its row; Menu toggles a row's help without moving focus, and on a card's row shows that card's and no other's; Escape closes a bubble before anything else; an icon-only button shows its tip once focus has rested on it; Menu in a text field shows nothing and the field goes on taking what is typed. The hover timer under a real pointer and the bubble's placement are looked at by hand: the testing backend has no pointer timing and no pixels.
