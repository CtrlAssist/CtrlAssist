# Older comments weren't all checked against the daemon

The SDK's and the protocol crate's rustdoc says what the daemon does with a request: when it refuses and with which code, what a reload starts, which pads a virtual pad's rumble reaches. Those statements are written by hand, in crates that don't hold the code they describe, and nothing checks them.

When both crates' docs were reworded for [the naming rules](../conventions.md#names), eight rounds of review read them against the daemon, the tray and the core. Each round that read a file for the first time found statements in it that weren't so, most of them written before the rewording: a Steam Controller said to be held and never hidden, a reload said to leave a setup as it was where a refused restart leaves it stopped, a refusal's cases listed short. All that were found are corrected. What no round read in full is the protocol's `profile.rs` between its presets and its checks, the SDK's tests beyond the comments the rewording changed, and the other crates' comments that the rename touched.

**Risk.** Low. A doc that is wrong misleads whoever writes a client from it; no code reads it. The refusals of `identify` are now said by what they mean, with examples, since a list of the daemon's cases was got wrong three times running.

**Mitigation.** A statement about the daemon in these two crates is checked against the daemon's code by whoever changes either. Where a doc can say what a code means and leave the cases to the refusal's message, it does.

**Closes when.** The files named above have been read against the code they describe; or the docs that list the daemon's cases are replaced by ones that don't.
