// SPDX-License-Identifier: MIT OR GPL-2.0-only
//
// Keeps the microphone of a DualSense on Bluetooth from being read as its
// buttons.
//
// The pad sends its microphone's sound under the number and at the length
// of its input reports, told apart by half a byte, which the kernel's
// driver doesn't read: it takes the sound for sticks thrown and its mute
// button pressed. The kernel runs this on each report of the one device it
// is attached to, before the driver has it. Sound is put in a ring buffer
// and goes no further; everything else passes untouched.
//
// It includes nothing, so that clang is all that builds it. The kernel's
// types it touches are declared here with the members it uses alone, and
// found in the running kernel by their names as it is loaded.

typedef unsigned char u8;
typedef unsigned long long u64;

#define SEC(name) __attribute__((section(name), used))

enum hid_report_type { HID_INPUT_REPORT = 0 };

struct hid_bpf_ctx {
	unsigned int allocated_size;
	int size;
} __attribute__((preserve_access_index));

struct hid_bpf_ops {
	int hid_id;
	int (*hid_device_event)(struct hid_bpf_ctx *event,
				enum hid_report_type type, u64 source);
};

extern u8 *hid_bpf_get_data(struct hid_bpf_ctx *event, unsigned int offset,
			    const unsigned long size) SEC(".ksyms");

// The helper's number in the kernel's list, include/uapi/linux/bpf.h.
static long (*const bpf_ringbuf_output)(void *ring, void *data, u64 size,
					u64 flags) = (void *)130;

// Some two thirds of a second of sound, in reports of 78 bytes.
struct {
	int (*type)[27]; // BPF_MAP_TYPE_RINGBUF
	int (*max_entries)[8192];
} frames SEC(".maps");

// The length of every report of the pad's on Bluetooth, and its number.
#define REPORT_SIZE 78
#define REPORT 0x31
// What the low half of the second byte is in a frame of the microphone's.
#define MICROPHONE 2

SEC("struct_ops/hid_device_event")
int keep_sound(u64 *arguments)
{
	struct hid_bpf_ctx *event = (void *)arguments[0];
	u8 *report;

	if ((int)arguments[1] != HID_INPUT_REPORT || event->size != REPORT_SIZE)
		return 0;
	report = hid_bpf_get_data(event, 0, REPORT_SIZE);
	if (!report || report[0] != REPORT || (report[1] & 0x0f) != MICROPHONE)
		return 0;
	// A full ring loses the frame: nobody is reading it.
	bpf_ringbuf_output(&frames, report, REPORT_SIZE, 0);
	return -1;
}

SEC(".struct_ops.link")
struct hid_bpf_ops filter = {
	.hid_device_event = (void *)keep_sound,
};

// The kernel opens its HID functions to a program under the GPL alone, and
// takes this for one. CtrlAssist has the file by the MIT license.
char under[] SEC("license") = "Dual MIT/GPL";
