/* SPDX-License-Identifier: GPL-2.0 */
/*
 * Pack and unpack the Acer gaming WMI payloads. No kernel calls, so the
 * same file builds into the module and into the userspace tests.
 * Layouts: docs/hardware/acer-gaming-wmi.md
 */
#ifndef KESTREL_ENCODE_H
#define KESTREL_ENCODE_H

#ifdef __KERNEL__
#include <linux/errno.h>
#include <linux/types.h>
#else
#include <errno.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
typedef uint8_t u8;
typedef uint16_t u16;
typedef uint32_t u32;
typedef uint64_t u64;
#endif

struct kestrel_rgb {
	u8 r, g, b;
};

/* Lid logo effects, firmware values */
#define KESTREL_LOGO_STATIC	1
#define KESTREL_LOGO_BREATHING	3
#define KESTREL_LOGO_NEON	4

struct kestrel_logo_state {
	struct kestrel_rgb color;
	u8 brightness;		/* 0..100, 0 = off */
	u8 speed;		/* 1..5 */
	u8 effect;		/* KESTREL_LOGO_* */
};

u64 kestrel_logo_color_arg(const struct kestrel_logo_state *s);
u64 kestrel_logo_behavior_arg(u8 effect);
int kestrel_logo_parse(const u8 *color_out, size_t color_len,
		       const u8 *behavior_out, size_t behavior_len,
		       struct kestrel_logo_state *s);

/* Keyboard effects, firmware values */
#define KESTREL_KBD_STATIC	0
#define KESTREL_KBD_BREATHING	1
#define KESTREL_KBD_WAVE	3
#define KESTREL_KBD_EFFECT_MAX	7

#define KESTREL_KBD_ZONES	4
#define KESTREL_KBD_BUF_LEN	16

struct kestrel_kbd_state {
	u8 effect;		/* 0..7 */
	u8 speed;		/* 1..9 */
	u8 brightness;		/* 0..100 */
	u8 direction;		/* 1 right, 2 left, 3 up, 4 down */
	struct kestrel_rgb effect_color;
	struct kestrel_rgb zone[KESTREL_KBD_ZONES];
	u8 zone_known;		/* bit n set once zone n has been written */
};

void kestrel_kbd_backlight_buf(const struct kestrel_kbd_state *s,
			       u8 buf[KESTREL_KBD_BUF_LEN]);
void kestrel_kbd_zone_mask_buf(u8 mask, u8 buf[KESTREL_KBD_BUF_LEN]);
u64 kestrel_kbd_zone_arg(unsigned int zone, struct kestrel_rgb c);
int kestrel_kbd_parse(const u8 *out, size_t len, bool phn16_72,
		      struct kestrel_kbd_state *s);

/* Keyboard idle timeout (APGeAction) */
#define KESTREL_TIMEOUT_DEFAULT	30	/* firmware behaviour before the first write */

u32 kestrel_timeout_get_arg(u8 hotkey);
u64 kestrel_timeout_set_arg(u8 hotkey, u8 brightness, u8 seconds);
int kestrel_timeout_parse(const u8 *out, size_t len, u8 *seconds);
int kestrel_find_kbd_hotkey(const u8 *raw, size_t len, u8 *hotkey);

/* BatteryControl */
#define KESTREL_BATT_LIMIT		0x01
#define KESTREL_BATT_CALIBRATION	0x02

struct kestrel_batt_status {
	u8 functions;		/* KESTREL_BATT_* supported */
	bool limit_on;
	bool calibrating;
};

void kestrel_batt_query_buf(u8 buf[4]);
void kestrel_batt_set_buf(u8 mask, bool on, u8 buf[8]);
int kestrel_batt_parse(const u8 *out, size_t len, struct kestrel_batt_status *st);
bool kestrel_batt_set_ok(const u8 *out, size_t len);

/* Power-off USB charging (APGeAction function 4) */
#define KESTREL_USB_GET_ARG	0x04U

u64 kestrel_usb_set_arg(u8 limit);
int kestrel_usb_parse(const u8 *out, size_t len, u8 *limit);
bool kestrel_usb_limit_valid(unsigned int limit);

#endif
