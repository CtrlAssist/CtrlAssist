// Run inside a stream's sandbox: makes a pad through the /dev/uinput the
// sandbox has, as a game's input layer does, and holds it.
#include <fcntl.h>
#include <linux/uinput.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

int main(void) {
  int fd = open("/dev/uinput", O_WRONLY | O_NONBLOCK);
  if (fd < 0) { perror("open /dev/uinput"); return 1; }
  struct uinput_setup setup = {.id = {.bustype = BUS_USB, .vendor = 0x1209, .product = 0x5eed}};
  strcpy(setup.name, "Stream Made Pad");
  struct uinput_abs_setup x = {.code = ABS_X, .absinfo = {.minimum = -32768, .maximum = 32767}};
  struct uinput_abs_setup y = {.code = ABS_Y, .absinfo = {.minimum = -32768, .maximum = 32767}};
  if (ioctl(fd, UI_SET_EVBIT, EV_KEY) < 0 || ioctl(fd, UI_SET_KEYBIT, BTN_SOUTH) < 0 ||
      ioctl(fd, UI_SET_KEYBIT, BTN_EAST) < 0 || ioctl(fd, UI_SET_EVBIT, EV_ABS) < 0 ||
      ioctl(fd, UI_ABS_SETUP, &x) < 0 || ioctl(fd, UI_ABS_SETUP, &y) < 0 ||
      ioctl(fd, UI_DEV_SETUP, &setup) < 0 || ioctl(fd, UI_DEV_CREATE) < 0) {
    perror("making the pad");
    return 1;
  }
  puts("made");
  fflush(stdout);
  pause();
  return 0;
}
