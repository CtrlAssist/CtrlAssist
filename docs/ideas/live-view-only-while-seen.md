# Following a pad only while the window is seen

The settings window follows the pad selected on its Pads page while a running profile has it, and the daemon publishes that pad's state for as long as it is followed, sixty times a second ([a pad's state beside the input thread](../architecture.md#a-pads-state-beside-the-input-thread)). A window that is minimized, or covered by a game, still follows it. So does one showing the list alone, where the detail is hidden in a narrow window.

**Why deferred.** Stopping needs the compositor's word that the window isn't seen, which Slint doesn't pass on, and the pane's word to the shell that its detail is hidden. What following costs the input path was measured and couldn't be told from not following.

**Would bring it in.** Slint saying when a window is occluded or minimized, or a measurement on a slower machine that shows the publishing matters.
