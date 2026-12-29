# Audio

A DualSense has a speaker, a headphone jack and a microphone, and can play sound as fine vibration, its **haptics**. A profile can send a game's sound to the controllers that play in it, and let the game hear their microphones, the same way it shares out their buttons and rumble.

It works with a **DualSense**, on a USB cable or over Bluetooth. [Over Bluetooth](#over-bluetooth) its microphone isn't heard, and it has to be hidden. Any other controller takes part in everything else as before, and the GUI says of one without a sound card that it carries no audio.

## Turning it on

On the GUI's **Profiles** page, in a mode of two controllers or in Disguise, the **AUDIO** card has two choices; the tray's menu and the terminal interface have the same two.

- **Speaker**: whose speaker or headphones the game's sound is heard on.
- **Microphone**: whose microphone the game hears.

| Choice | Who |
|---|---|
| **Off**, the default | Nobody. With both at Off, CtrlAssist makes no sound device. |
| **On** | Every controller of the profile, at once. Two microphones are mixed. |
| **Primary only**, **Assist only** | That one. |
| **Active pad** | Whoever has control in Toggle, so the sound is handed over with the controls. In the other modes, both. |

Disguise, with its one controller, has **Off** and **On**.

A change is taken up as the profile runs, and the game notices nothing. A custom profile can do more, such as a microphone that is heard only while its player holds a button: see [Audio in the full form](./configuration.md#audio).

## Sending a game's sound there

While the profile runs, your system has a new output and a new input, each called **CtrlAssist** and the profile's name, such as **CtrlAssist couch**. CtrlAssist never changes which device your system uses, so choose it yourself, either way:

- in the game's own sound settings, if it lists devices; or
- as the output, and the input, in your desktop's sound settings, which then carry everything else you play too.

The volume of that device is the volume of the game on the controllers.

**Some games find a DualSense's own sound card** and play to it directly, going past the profile: that controller is heard, and Speaker changes nothing. If a game does that only because the controller is your default output, choose CtrlAssist's device as the default instead.

## Speaker or headphones

Plug headphones or a headset into the controller and the sound moves to them; unplug them and it is back on the speaker. The microphone does the same: the headset's while one is plugged in, and the controller's own otherwise.

The controller has **one speaker. On USB it plays only the right side** of a game's sound: games that play something meant for the controller are unaffected as a rule, and a whole game's stereo sound loses its left side there. Over Bluetooth the speaker has both sides together. Headphones have each side either way.

## Haptics follow Rumble

What a DualSense game plays to be felt travels as sound, on two more channels of the same device. CtrlAssist sends it where the game's rumble goes, so it is **[Rumble](./profiles.md#rumble)** that says who feels it, and not Speaker. A profile with either audio choice set carries it.

For haptics, the [hiding service](./profiles.md#visibility) matters. A DualSense plays either rumble or haptics, never both at once, and one that is only grabbed stays on rumble after the first time a game rumbles it: its haptics are then gone, usually until it is plugged in again.

**A game under Proton sends a virtual DualSense on USB no haptics.** Proton finds a DualSense's sound card by the USB device the controller and its card both hang from, and a virtual controller has none, so the game gives it rumble and trigger effects, but never the effects it authors for the actuators, its **authored haptics**. Making CtrlAssist's device your desktop's default output doesn't bring them back: the game's stereo sound fills the haptics channels too, and the controllers vibrate to its whole mix, music and voices, which is **audio-to-haptics**, not the game's own. Under GE-Proton, a virtual DualSense [On Bluetooth](./profiles.md#identity) is sent them: see [Haptics source](#haptics-source).

## Haptics source

With [On Bluetooth](./profiles.md#identity), a game under GE-Proton writes its own haptics to the virtual DualSense, beside the sound it plays the virtual controller's sound device, whose rear pair the actuators play too. **Haptics source** says which the DualSenses behind it on Bluetooth feel:

| Choice | Feels |
|---|---|
| **Auto**, the default | The game's own haptics while it sends them, and the sound otherwise. |
| **Game only** | The game's own haptics alone. |
| **Sound only** | The sound alone, as its rear pair plays it. |
| **Both** | The two together. |

A controller behind it on a USB cable has its sound by the system's links and is left as it is. One behind several virtual DualSenses on Bluetooth, as in **Multicast**, feels the game's haptics of only the first of them. Changing it is taken as the setup runs: the game sees nothing change.

## Over Bluetooth

Linux gives a DualSense on Bluetooth no sound card, so CtrlAssist sends it its sound itself: the speaker or headphones, and haptics. Three things differ from USB.

- **The controller has to be hidden.** Only the [hiding service](./profiles.md#visibility) can open the way the sound goes in. One that is only grabbed is said to have no sound card, and is silent.
- **Its microphone isn't heard.** Linux takes the microphone's sound there for button presses, so CtrlAssist leaves it off. Use the cable, or another microphone.
- **Sound has to come through a profile.** The controller isn't in your system's list of devices; CtrlAssist's own device is.

No sound? See [Troubleshooting](../operations/troubleshooting.md#no-sound-from-the-controller).
