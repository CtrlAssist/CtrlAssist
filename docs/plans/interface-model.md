# One interface model

## State

- **Status:** planned with the maintainer on 2026-12-25, by question and answer; the decisions under Answered are theirs, and the others are this plan's, to be turned down where they are wrong. Built and merged: what is shown (#158), the requests, their lanes, the asking and the one driver (#159), the daemon taking a kept change up (#160), what is said of a request and what is on its way for each profile (#161), and the removal of `stale`, the update rpc and its cost (#169).
- **Branches:** a GitHub Stack from `main`, a pull request for each piece: `feat/asking-two-lanes`, then the window's rename and what it holds, the tray, and the plan retired.
- **Next action:** the window's rename made the model's one request, and its own things held (what was asked last, what is going, a rename to follow) a value of the model's; then the tray onto the one asking; then the last step.

## Goal

What an interface shows of the daemon's state, and what it asks of the daemon, written once: for the settings window, the terminal interface and the tray, and for [the web interface](../architecture.md#the-web-interface), which begins as a fourth renderer of it. An interface is left with drawing and input.

Each has its own today, and they are kept alike by hand: the terminal interface's tones were set to the window's by reading the window's code. A fourth copy is what this plan is ahead of.

## What is there now

Read on 2026-12-25. The window's `pads.rs`, `setups.rs` and `live.rs` and the tray's `tray.rs` were read by their outlines only; the step that moves each reads it whole.

| What | The window (`ctrlassist-gui-app`) | The terminal interface (`ctrlassist-tui`) | The tray (`ctrlassist-tray`) |
|---|---|---|---|
| A profile's status | `status::Status`, eleven of them, three being of its own requests (Unfinished, Saving, Applying); `status::of` over a plan worked out by `plan_of` | `view::Status`, eight; `View::status` | no type: a setup's phase in `tip::setup_line` and `menu::phase_row`, and `tip::ready` for what could start |
| Its word | `Status::word`, gettext | `Status::word`, English in the code | sentences of its own, gettext in its own domain |
| Its tone and mark | `Status::tone`, a chip's name as text | tones in `draw::tone`, marks in `Status::mark` | an icon for each phase |
| A pad's label, how it is connected, a part's name, an identity's name | `profiles::pad_label`, `profiles::connection`, `status::capitalized`, `status::identity` | `view::pad_label`, `view::connection`, `View::pad_name` | `menu::capitalized`, `menu::short`, `menu::virtual_name`, `View::pad_name` |
| The lists and their order | `profiles::rows`, `pads.rs` | `View::listed_profiles`, `View::listed_pads`, `View::profiles_naming` | `menu::listed`, `menu::pad_entries` |
| A profile's detail | `profiles::field_row`, `use_row`, `taken_row`, `output_row`, `setup_note`, `amiss` | `app::profile_rows`, `app::node_choices`, `View::form_of` | `menu::field_entries`, `pad_entry`, `choice_entry`, `number_entry`, `switch_entry`, `part_entries`, `control_entries`, `amiss_entries` |
| How the daemon is | `state::health`, `Snapshot::daemon_health` and its neighbors, `reload_summary` | `view::hiding_word`, the daemon's line in `draw.rs` | `menu::status_text`, `menu::mismatch_text` |
| What is asked | `profiles::Op` with `Ask` and `Change` | `app::Request` | `tray::Action`, from `menu::Command` |
| Which request waits for which | `Op::lane`, `stops`, `ends_with_its_setup`, `carried_by`, over the SDK's `Lanes` | `Request::lane`, `stops`, `ends_with_its_setup`, in `lanes::Asking` over the same | `Action::lane`, `stops`, `ends_with_its_setup`, in `lanes.rs` over the same, with lanes for a pad and for the profile last used |
| What is held until the daemon answers | `Progress`, and five thread-locals in `profiles.rs` (what was asked, what is pending, what is going, a rename to follow); the SDK's `PendingPicks` | `App`'s own fields; `unrenamed` | `state::Asked` and `answered` |
| What a refusal says | `Ask::refused`, `refused`, a banner | `App::refuse`, on the status line | `state::untaken`, a notification |

The SDK already holds what the three took from each other before: the snapshot, `Lanes`, `PendingPicks`, a preset's fields, and the binding by re-export.

## Decisions

- **Both halves:** what is shown (statuses, labels, lists, a profile's detail, the daemon's health) and what is asked (the requests, their order, what is held, what came of each, what a refusal says).
- **A module of the SDK,** `ctrlassist::interface`, beside the snapshot, the lanes and the picks it is built on.
- **Behind a feature of the SDK,** `interface`, since the SDK is published and a client that only watches the daemon shouldn't link gettext for it. The window, the terminal interface, the tray and the web service turn it on.
- **Its text is its own, in gettext, in a domain of its own,** looked up by name as the tray's is, so that a process's default domain is left alone: the window's stays the window's. A third template, extracted and checked by the recipes that do the other two, and catalogs installed as the tray's are.
- **The terminal interface shows the model's text and is translated by nothing yet.** gettext answers with the source string until a process takes its locale, which the terminal interface doesn't. Taking it is a later switch, with the rule the tray has: before any thread.
- **What the daemon serves stays English,** as now: a preset's field labels and choices, why a setup failed, a refusal's own words. The model's sentences go around them.
- **The model gives values and text, not widgets.** A status is an enum with its word, and its tone and its mark as enums; a profile's detail is rows of plain data. The window turns a tone into a chip's name, the terminal interface into a color, the tray a mark into an icon. Nothing in the model names Slint, ratatui or a tray's menu.
- **Logic goes by the values, never by the text,** as the window's `Status` already says of itself.
- **One request type,** with the lane rules written once. An interface that has no way to ask something doesn't ask it; nothing is removed from one that has.
- **What is held is a value of the model's,** not thread-locals and not an interface's own fields: what was asked and not answered, per profile, out of which Saving, Applying and Unfinished are said. So the terminal interface and the web interface gain them.
- **The tray moves where it shows the same thing,** and keeps what is its own: its icons, its notifications and what counts as news, the profile it last used.
- **Each interface keeps its own drawing, input and layout,** and what only it has: the window's couch mode, navigation and live view; the terminal interface's cursor and keys; the tray's menu tree.

## Steps

Each is a commit, or a few, that passes `prek run -a`; the tests that make pads run in CI. The order is from what the three agree on most to what they differ in most, and within a step the terminal interface moves first, being the smallest and the one with nothing translated to lose.

1. **The module, its feature and its domain,** with the status as its first inhabitant: the type, its word, tone and mark, and how a profile's is worked out. The template and the recipes; `docs/i18n.md`. The three on it, the window's three states of its own requests staying the window's until the requests move. Verified by the status tests of the three, moved to the model and run once, and by the window's and the tray's pseudo-catalog runs showing no plain English where there was none.
2. **The labels:** a pad's, how it is connected, a part's name, an identity's name, a profile's shown name, how pads are hidden, the daemon's health and a version that differs.
3. **The lists:** the profiles and the pads in their order, the profiles that name a pad.
4. **A profile's detail:** its fields with their choices and what each shows now, its parts and the pad each has or means, its virtual pads, who has control at each node, what is amiss with its setup.
5. **The requests:** one type for all an interface asks of the daemon, and its outcomes. Of a profile or its setup: keep a change, start, stop, update, hand over, copy, rename, delete. Of a pad: identify, forget. Of the daemon: reload, and what an update would cost. A rename is one request that does both of its steps and has "kept under the new name, and the old couldn't be deleted" as an outcome of its own. What is an interface's own stays its own: the tray's aim and its opening of the window, leaving.
6. **The order they are asked in:** the lanes' rules written once, a lane for each profile and for each pad as the tray has them and none for a reload or a question; a stop past what is under way; a later change in place of one still waiting. And the one driver that asks in turn and hands back what came of each. The three drivers go; the SDK's `Lanes` stays under the one.
7. **A change is taken up at once,** by the daemon, once [a kept profile is the one that runs](kept-profile-runs.md). Until then the model's request for keeping a change asks the setup to take it, as the tray's did. After it, that asking goes from the model, with the Update request and what it costs, the window's Update dialog and the terminal interface's Update row; a restart that came of a change is said once, in a sentence of the model's, from what keeping it answered. The pad a pick put on a part is identified once the change is kept, as now.
8. **What is held:** asked and not answered, for each profile; a pick shown until it is kept; a rename followed; and Saving, Applying and Unfinished said out of it. The window's thread-locals go, and the terminal interface and the tray say the three statuses where they show a status.
9. **What a refusal says:** one sentence for each kind of request, the daemon's own reason beside it. The window shows the two on its banner, the terminal interface on its status line, the tray in a notification; their own wordings go. What an outcome says where more than one interface says it, as a rename's or a reload's.
10. **The architecture, the conventions and the plan retired:** the SDK's row, the clients' account, the i18n doc's list of what stays English; what was left unshared, and why, as an idea.

On a screen: the window's and the tray's pictures (`just docs-screenshots`, `just docs-tray-shots`) are drawn again after each step that moves them and looked at for what changed; a wording that changes because two interfaces differed is listed under Deviations with which one was kept. Nothing is owed on hardware.

## Not in it

- **The web interface,** which is built: [the architecture](../architecture.md#the-web-interface) has it.
- **Bringing the terminal interface up to the window** in what it does. A shared model makes that cheaper and is not that.
- **The window's Settings and About pages,** the tray's notifications, the diagnostic bundle.
- **Translating the terminal interface,** beyond its text now being messages.

## Answered

By the maintainer, 2026-12-25.

- **Before the web interface,** as a plan of its own.
- **How much:** what is shown and what is asked.
- **Where:** a module of the SDK.
- **Its text:** the model's, in gettext.
- **The tray:** yes, where it shows the same thing.
- **Behind a feature of the SDK:** yes.
- **Pull requests:** three, the later ones stacked on the first. What is shown, the first four steps, with this plan and the web interface's on its branch; what is asked, the next five; then the last.
- **Where two interfaces word a thing differently:** the window's is kept, and each case is listed under Deviations.
- **A pad's label:** the window's form, with a space on each side of the dot, in every interface, though the terminal interface needs a few more columns for it.
- **The daemon's health:** the window's five states, worked out once; each interface draws them its own way and keeps its own sentence around them.
- **The window's move onto a profile's detail:** a kind of row at a time, each in its own commit with the window's tests passing.
- **The shared messages say "pad",** as the window does; the terminal interface's lines that say "controller" change as they move into the model, and those that stay its own with them.
- **One wording:** a setup's line and what is amiss are one short line everywhere, and the tray shows it whole.
- **The tray's test** is taught the model's template.
- **The tray's menu** lists profiles in the shared order, running first.
- **A field's value:** "Not chosen"; "On" and "Off"; and for a part named by model, the pad and that any of its model would do, the model by a remembered pad's name where there is none.
- **The tray's Pads menu and tooltip** take the shared label; a setup's rows are the model's, in one wording; the guide's pictures are drawn again at the end of the first pull request; and the later pull requests are stacked on it.
- **The requests,** on 2026-12-25: a change to a running profile is taken up at once, always, in all three; a rename is one request in the model; a refusal is one sentence of the model's that each interface shows its own way; and identify, forget and reload are the model's requests too.
- **The request flow's order and its notices,** on 2026-12-25: the tray onto the requests next, then the one driver, then the window onto both. A restart a change caused is said once it has happened, in one sentence of the model's, by all three. A setup whose profile was changed some other way, as by a hand edit and a reload, takes it up at once too, so Update and its question of cost go from every interface.
- **The second pull request is stacked on the first,** opened into its branch. CI ran only for a pull request into `main`, so it had none at first; the workflow was taught to run for a pull request into any branch on 2026-12-26, when the daemon's change came to sit on top of it.
- **Who takes a kept change up,** on 2026-12-25: the daemon, for every change, however it came to be kept, with the setup's stale mark, the update rpc and its question of cost removed. That is [a plan of its own](kept-profile-runs.md), next on the stack after this plan's requests; this plan's seventh step is then the clients no longer asking for it.
- **The first pull request is opened after two steps,** ready for review, so that CI's tests that make pads judge each step as it is pushed.

## Open

- **The module's name,** `interface` here; and the domain's, `ctrlassist-interface`.

## Deviations

- **The model's status has the three of an interface's own requests from the start** (Unfinished, Saving, Applying), with their words and tones, where the plan had them stay the window's until the requests move. Only the window says them yet; which of them a profile is in is still worked out there.
- **The terminal interface says Wrong of a profile that can't be worked out though the daemon found nothing wrong with it,** as the window does, where it said Waiting. No daemon publishes such a profile; its tests' default profile did, and now carries the keys a daemon publishes for one that lacks only its pads, so it reads Not set up.
- **The tray keeps its own sentences for a setup's phase** (`"{0}: Held · {1}"`, `"{0} (Held)"`), a sentence being one message: it goes by the model's status and not by its word. Its list of what could start is the model's Ready.
- **`Status::exists` is `has_setup`,** by the conventions' predicate names.
- **The terminal interface labels a pad as the window does,** "DualSense Wireless Controller · 4e:14" where it had "·4e:14", the window's form being the one kept. The label is a column longer, so in a terminal of 100 columns the longest of the usual names loses the last character of its tag in the pads list and on the line that says who has control; its tests draw those two screens a few columns wider, and the guide's picture is drawn again.
- **The tray's fallback name for a virtual pad is the identity's own,** "Steam Controller", where it capitalized what a profile writes, "Steam-controller": the window's is kept.
- **The labels are those the interfaces already said alike:** a part's name, an identity's, a virtual pad's, a pad's with its tag, and how a pad is connected. What a pad is in a pick (not connected, in another profile, closed, changing places) is said differently by each and comes with a profile's detail, and the daemon's health with the lists, since each needs its values first.
- **The terminal interface says a daemon is a patch release apart,** in its header: "daemon ● 0.5.2, this command 0.5.1 · hiding service", which it didn't say at all. The window's five states of a service's health are the model's, and whether a service runs, as far as its client can tell, with them; the tray's version mismatch is the model's Incompatible, in the tray's own sentence.
- **The lists take the window's order.** Pads: the connected first, by name whatever its capitals, then by id; the terminal interface compared capitals, and the tray listed them as published, by id, in its pads menu and in a part's choices. Profiles: those with a setup first, and among each the default and then by name; the terminal interface didn't put the default first. Virtual pads: by their setup's name.
- **The tray's menu takes the shared order of profiles too,** those with a setup first, at the maintainer's word on 2026-12-25, where it had the default first and then by name whether or not they ran. Its rows change places as a profile starts or stops.
- **The terminal interface lists, under a pad, the profiles that name it by its model too,** as the window does, where it listed only those that name it exactly; each with the status the model gives.
- **A pad that isn't connected is said so in the terminal interface's pick whichever setup is held for it,** as the window and the tray say it, where it said the setup. What a pad is as a choice is one value of the model's (free, disconnected, in another profile's setup, closed), and the part a pick would move is worked out once; each interface keeps its sentence for them.
- **How a profile or its setup is, and what is amiss with a setup, are each one short line that every interface shows,** at the maintainer's word on 2026-12-25 for more uniformity: "Held: a pad it needs is missing", "Games see the Xbox pad at event27", "Primary isn't hidden: some games see it twice and stutter". The window loses its second sentences, which said what still works and what to do ("Its virtual pad stays, and the rest plays on.", "Set Visibility to Hidden."), and its lines their full stops; the terminal interface's hints beside Start and Stop are the model's lines, saying "pad", and its separate line for a setup's reason is gone into them; the tray shows the model's lines whole. The guide's troubleshooting page says where to look for the hiding service instead.
- **The tray's test that every string it shows is a message reads the model's template too,** the model bracketing its messages for a test that asks (`interface::collect_messages`), so the tray's three messages for what is amiss are gone.
- **What a field stands at is one text,** at the maintainer's word on 2026-12-25. A pad by its label with its tag, "(not connected)" where it isn't; nothing chosen, "Not chosen", where the terminal interface had "— choose —", the tray "not chosen" and the window an empty dropdown; a switch "On" or "Off", where the terminal interface had them in small letters. A part named by model says the pad it has or a start would give it and that any would do, "8BitDo Pro 2 · 02:03 (any of its model)", where the window said "Any pad of model 054c:0ce6", the tray the pad alone and the terminal interface what the profile wrote; with no such pad, "Any DualSense Wireless Controller" by a remembered pad's name, and the numbers only where the daemon knows no pad of the model.
- **The tray labels a pad by its name and tag wherever it names one,** its Pads menu and its tooltip too, at the maintainer's word on 2026-12-25. Its choices say "(not connected)" where they said "(disconnected)".
- **A pad's label cuts a long name, for every interface,** at 32 characters with "…", the tag after it kept whole: "Sony Interactive Entertainment… · 00:01"; a virtual pad's name is cut the same, which cuts the Xbox identity's own, "Microsoft Xbox Series S|X Contr…", by five characters; the maintainer kept the limit at 32 on 2026-12-25, at which the tray's pictures are known to fit.
- **A running setup's parts and virtual pads are each one text:** a part's pad by its label, "(not connected)" after it where the pad left, and "Waiting for a pad that fits" where it has none; a virtual pad by the name a game sees and its node, "Xbox at event27", or "(not made)". The terminal interface said "⏸ away" and "◆ xbox /dev/input/event27", the tray "disconnected" and the name alone; the window's header names a part's pad with its tag.
- **The terminal interface is first onto the model's requests,** its own request type, its lanes' rules and its asking of the daemon gone; its words for what came of a request stay its own until a refusal's sentence is the model's. What it asks of a pad now waits its turn on the pad's lane, as the tray's does, where it was asked at once; and leaving is a flag of its own state, no request.
- **The lanes' rules came with the request type,** being a few lines on it, where the plan had them a step later; the one driver is still to come.
- **A change kept is taken up at once by the model's request itself,** which came with the tray's move, the tray's own keeping-and-applying being that already: kept, then the setup running the profile told to take it, unless the text kept is still short of its pads; a restart and a change kept and not taken are outcomes of their own. So the terminal interface takes a change up at once now, and says "couch restarted to take the change" on its status line, in its own words until the sentence is the model's.
- **The tray keeps its own type for a click,** which has what is only the tray's beside what it asks of the daemon, and gives the model's request for the second kind in one place; its lanes' rules and its asking are the model's through that. Folding the two types into one is left until the one driver, which is what would use it.
- **The one driver is the terminal interface's, moved whole into the model** with its tests, being the plainest of the three: requests in, each answer out with whether a stop was sent past it. It carries no change over another yet; that comes with the window, which is the one that does.
- **What is said of a request is the model's,** a sentence for each thing that can come of each kind, the daemon's reason beside it, taking the window's sentences: "The profile couldn't be started", "The change to 'couch' was kept, but the running profile couldn't take it up". The terminal interface's status line and the tray's notifications say them, where the first had "couldn't start couch" and the second "Couldn't start couch": neither names the profile in the sentence now, as the maintainer chose, though a notification has no row to say which. The terminal interface no longer says "forgot", "deleted" or "is now" of what its list shows; a reload's line is the window's, in the model.
- **Built out of the plan's order, on a branch above the daemon's change:** a refusal's sentence before what is held and before the tray and the window are on the one asking, being the part that stands alone. The window keeps its own copies of these sentences until its requests are the model's.
- **The removal of `stale`, the update rpc and its cost is moved to the top of the stack,** a pull request of its own after the model's: the daemon's own tests drive every path of an update through that rpc, and are to be rewritten to drive it through a put before it can go.
- **The window asks the daemon through the model's requests,** as the tray does: its own type for a request stays, with what the window alone keeps of one (a change's number, whether it is a rename), and gives the model's request in one place. Its asking of the daemon, its lanes' rules and its sentences for a refusal are the model's through that, identify and forget among them. A rename is still its two steps there, a copy and then a delete on the old name's lane, with the selection following: making it the model's one request, and the window's driver the one asking, are left with what is held, the three being one piece of the window's code.
- **What is on its way for each profile is a value of the model's,** `UnderWay`: the window's own count of it is that type now, and the terminal interface keeps one, so its rows say Saving… and Applying… as the window's do. Applying is said from the asking, where a setup runs the profile a change is made to, the daemon taking the change up before it answers; the one asking hands back what a stop ended, so that those are counted as on their way no longer. The tray says a setup's phase and no status of a profile at rest, so it says neither. The window's other things held (what was asked last, what is going, a rename to follow) stay its own with its driver.
- **The one asking takes whatever is asked in turn,** by a trait, `InTurn`, that says where a request waits and what it is to a stop: the model's request is one, and so is the window's own type for a request, by the request it makes. So the window's driver is the model's now, its own gone, with its request type and its rename in two steps still as they were. The asking hands back what a stop ended and what was passed over for a later change that carries it, and says of an answer whether a stop was sent past it.
- **A request may wait its turn on two lanes,** by the maintainer on 2026-12-28: a rename is of the name a profile has and of the name it gets, begun once its turn has come on both and holding both until it is answered. On the old name's lane alone, as the model had it, a change to the new name asked while the rename waited had nothing to wait behind, could reach the daemon first, and was then written over by the rename's older text: the window lets a person do just that, its selection going ahead to the new name, which is why it kept a rename as two steps of its own. A request is put on both lanes as it is asked, so two renames that cross are done in the order asked and neither holds a lane the other waits for. Only a request on one lane is ended by a stop or passed over for a later change. The window holding back what is asked of the new name, a rule for each interface to remember, was the way not taken.
- **A later change takes the place of one still waiting, in the terminal interface too,** which asked each in turn: of two picks made while a start is under way only the second is asked, and both are settled.
- **The tray's driver is still its own,** with a lane of its own for the profile last used and its own way of saying what became of a click; its type for a click could be asked in turn by the same trait.
- **The window binds the model's catalogs to its source tree's `lang/`,** where its own are read from until something installs them, and the made-up language is written there for both.
