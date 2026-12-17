# Audio

A DualSense has a speaker, a headphone jack and a microphone, and can play sound as fine vibration, its **haptics**. A profile can send a game's sound to the controllers that play in it, and let the game hear their microphones, the same way it shares out their buttons and rumble.

It works today with a **DualSense on a USB cable**. Over Bluetooth a DualSense has no sound of its own on Linux, and that is still to come. A controller without a sound card takes part in everything else as before, and the GUI says that it carries no audio.

## Turning it on

On the GUI's **Profiles** page, in a mode of two controllers, the **Audio** card has two choices; the tray's menu and the terminal interface have the same two.

- **Speaker**: whose speaker or headphones the game's sound is heard on.
- **Microphone**: whose microphone the game hears.

| Choice | Who |
|---|---|
| **Neither**, the default | Nobody. With both at Neither, CtrlAssist makes no sound device. |
| **Both pads** | Both controllers, at once. Two microphones are mixed. |
| **Primary only**, **Assist only** | That one. |
| **Active pad** | Whoever has control in Toggle, so the sound is handed over with the controls. In the other modes, both. |

A change is taken up as the profile runs, and the game notices nothing. A custom profile can do more, such as a microphone that is heard only while its player holds a button: see [Audio in the full form](./configuration.md#audio).

## Sending a game's sound there

While the profile runs, your system has a new output and a new input, each called **CtrlAssist** and the profile's name, such as **CtrlAssist couch**. CtrlAssist never changes which device your system uses, so choose it yourself, either way:

- in the game's own sound settings, if it lists devices; or
- as the output, and the input, in your desktop's sound settings, which then carry everything else you play too.

The volume of that device is the volume of the game on the controllers.

**Some games find a DualSense's own sound card** and play to it directly, going past the profile: that controller is heard, and Speaker changes nothing. If a game does that only because the controller is your default output, choose CtrlAssist's device as the default instead.

## Speaker or headphones

Plug headphones or a headset into the controller and the sound moves to them; unplug them and it is back on the speaker. The microphone does the same: the headset's while one is plugged in, and the controller's own otherwise.

The controller has **one speaker, and it plays only the right side** of a game's sound. Games that play something meant for the controller are unaffected as a rule. A whole game's stereo sound loses its left side there, and has both sides in headphones.

## Haptics follow Rumble

What a DualSense game plays to be felt travels as sound, on two more channels of the same device. CtrlAssist sends it where the game's rumble goes, so it is **[Rumble](./profiles.md#rumble)** that says who feels it, and not Speaker. A profile with either audio choice set carries it.

For haptics, the [hiding service](./profiles.md#visibility) matters. A DualSense plays either rumble or haptics, never both at once, and one that is only grabbed stays on rumble after the first time a game rumbles it: its haptics are then gone, usually until it is plugged in again.

## What has been tried

A DualSense on USB, on NixOS with KDE Plasma: the speaker, headphones, both microphones, the hand-over between them as a headset is plugged in, and Cyberpunk 2077 under Proton with its sound, haptics and adaptive triggers. Two DualSenses at once, a DualSense Edge, and other games have not been. If yours does something else, please [say so](https://github.com/CtrlAssist/CtrlAssist/issues).

No sound? See [Troubleshooting](../operations/troubleshooting.md#no-sound-from-the-controller).
