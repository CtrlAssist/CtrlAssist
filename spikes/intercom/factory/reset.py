"""Throwaway: resets a DualSense's USB port, in place of unplugging it.

Finds the pad by its vendor and product and asks the kernel to reset its port
(USBDEVFS_RESET), which the seat user may do only where the pad's USB device node
is theirs to write. Prints the node it reset."""
import fcntl, glob, os, sys
for dev in glob.glob("/sys/bus/usb/devices/*"):
    try:
        if open(dev + "/idVendor").read().strip() != "054c" or open(dev + "/idProduct").read().strip() != "0ce6":
            continue
    except OSError:
        continue
    node = "/dev/bus/usb/%03d/%03d" % (int(open(dev + "/busnum").read()), int(open(dev + "/devnum").read()))
    fd = os.open(node, os.O_WRONLY)
    fcntl.ioctl(fd, 0x5514, 0)  # USBDEVFS_RESET
    os.close(fd)
    print("reset", node)
    sys.exit()
sys.exit("no DualSense on USB")
