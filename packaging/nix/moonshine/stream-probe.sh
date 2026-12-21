# Run inside a stream's sandbox, in place of a game: keeps saying, in the
# user's home where the check can read it, which input and raw nodes the
# sandbox has, whose they are by name, and whether they open; and what SDL
# makes of them.
PATH=/run/current-system/sw/bin
out="$HOME/stream-view"
# Asked to, makes a pad of its own as a game's input layer does, through the /dev/uinput the
# sandbox has.
# And one SDL that stays for as long as the stream does, as a game's does: it keeps the pads it
# opened open, and looks for pads only when it is prompted to.
SDL_VIDEODRIVER=dummy ctrlassist-sdl-probe 100000000 >"$HOME/stream-sdl-held" 2>&1 &
made=
while :; do
  if [ -z "$made" ] && [ -e "$HOME/stream-make-pad" ]; then
    stream-make-pad >"$HOME/stream-made" 2>&1 &
    made=1
  fi
  {
    for node in /dev/input/event* /dev/input/js* /dev/hidraw*; do
      [ -e "$node" ] || continue
      base=${node##*/}
      case "$base" in
        hidraw*) name=$(sed -n 's/^HID_NAME=//p' "/sys/class/hidraw/$base/device/uevent" 2>/dev/null) ;;
        *) name=$(cat "/sys/class/input/$base/device/name" 2>/dev/null) ;;
      esac
      if (: <"$node") 2>/dev/null; then state=open; else state=closed; fi
      printf '%s\t%s\t%s\n' "$node" "$name" "$state"
    done
  } >"$out.tmp"
  mv "$out.tmp" "$out"
  SDL_VIDEODRIVER=dummy ctrlassist-sdl-probe 1200 >"$HOME/stream-sdl.tmp" 2>&1
  mv "$HOME/stream-sdl.tmp" "$HOME/stream-sdl"
done
