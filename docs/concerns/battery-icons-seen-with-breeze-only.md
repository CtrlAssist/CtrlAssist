# A pad's battery icon was only ever seen with Breeze

The window and the tray show a pad's battery as the desktop theme's icon ([the architecture](../architecture.md#battery)). Every look at them was on KDE Plasma with Breeze.

- **Other themes' names are from reading.** Adwaita's and Yaru's `battery-level-N-symbolic`, their `-charging` forms and `battery-level-100-charged-symbolic` are asked for after Breeze's, by a reading of the themes' trees on 2026-12-19. Neither theme was installed to see one resolve.
- **The level's rounding is Plasma's on every desktop,** the maintainer's choice. GNOME's own icons round down, so beside them a pad's shows a step fuller.
- **The whole-icon tint was never drawn.** An icon whose theme names no colors by role is tinted one color, the window's text, or its warning or danger color when low; Breeze's take the colors part by part, so the other path has no picture.
- **The lookup tries each name across every theme before the next name.** On a GNOME machine with Breeze's icons installed too, Breeze's name, asked first, wins over the desktop's own.
- **The tray's icons are the host's to draw.** They were seen right in Plasma's menu; another host may draw a symbolic icon in one color, with no red for a low battery.

**Risk.** Low. The worst is an icon missing, where the window falls back to its dot and the tray to a pad's icon, or one in a single color.

**Mitigation.** None needed; the level in words is in the window's detail, the terminal interface and `ctrlassist pads`.

**Closes when.** The Pads page and the tray's Pads submenu have been looked at on GNOME with Adwaita or Yaru, with pads at a low level, charging and full.
