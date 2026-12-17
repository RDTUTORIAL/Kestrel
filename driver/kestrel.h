/* SPDX-License-Identifier: GPL-2.0 */
#ifndef KESTREL_H
#define KESTREL_H

#include <linux/bits.h>
#include <linux/device.h>
#include <linux/led-class-multicolor.h>
#include <linux/leds.h>
#include <linux/mutex.h>
#include <linux/power_supply.h>
#include <acpi/battery.h>

#include "encode.h"

#define KESTREL_GUID_GAMING	"7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56"
#define KESTREL_GUID_APGE	"61EF69EA-865C-4BC3-A502-A0DEBA0CB531"
#define KESTREL_GUID_BATT	"79772EC5-04B1-4BFD-843C-61E7F77B6CC9"

/* AcerGamingFunction method IDs (BIOS MOF) */
#define KESTREL_M_SET_LED		2
#define KESTREL_M_SET_RGBKB		6
#define KESTREL_M_SET_LED_BEHAVIOR	10
#define KESTREL_M_GET_LED_BEHAVIOR	11
#define KESTREL_M_SET_LED_COLOR		12
#define KESTREL_M_GET_LED_COLOR		13
#define KESTREL_M_SET_KBBL		20
#define KESTREL_M_GET_KBBL		21
/* APGeAction */
#define KESTREL_M_APGE_SET		1
#define KESTREL_M_APGE_GET		2
/* BatteryControl */
#define KESTREL_M_BATT_GET		20
#define KESTREL_M_BATT_SET		21

#define KESTREL_CAP_LOGO		BIT(0)
#define KESTREL_CAP_KBD_RGB		BIT(1)
#define KESTREL_CAP_KBD_TIMEOUT		BIT(2)
#define KESTREL_CAP_CHARGE_LIMIT	BIT(3)
#define KESTREL_CAP_CALIBRATION		BIT(4)
#define KESTREL_CAP_USB_CHARGE		BIT(5)
#define KESTREL_CAP_COUNT		6

struct kestrel;

struct kestrel_zone {
	struct kestrel *k;
	unsigned int index;		/* 0 = leftmost */
	struct led_classdev_mc mc;
	struct mc_subled sub[3];
};

struct kestrel {
	struct device *dev;
	struct mutex lock;		/* serialises firmware calls and cached state */
	unsigned long caps;

	struct led_classdev_mc logo_mc;
	struct mc_subled logo_sub[3];
	struct kestrel_logo_state logo;
	bool logo_touched;

	struct led_classdev kbd_bl;
	struct kestrel_zone zones[KESTREL_KBD_ZONES];
	struct kestrel_kbd_state kbd;
	bool kbd_touched;

	u8 hotkey;
	u8 kbd_timeout;
	bool timeout_touched;

	struct acpi_battery_hook batt_hook;
	struct power_supply *battery;
	bool charge_limit;
	bool charge_touched;
};

/* wmi.c */
int kestrel_wmi_call(struct kestrel *k, const char *guid, u32 method,
		     const void *in, size_t in_len, u8 *out, size_t *out_len);
int kestrel_wmi_set(struct kestrel *k, const char *guid, u32 method,
		    const void *in, size_t in_len);

/* core.c */
ssize_t kestrel_show_choice(char *buf, const char * const *names, size_t n,
			    size_t active);

/* logo.c */
extern const struct attribute_group kestrel_logo_group;
int kestrel_logo_probe(struct kestrel *k);
void kestrel_logo_resume(struct kestrel *k);

/* kbd.c */
extern const struct attribute_group kestrel_kbd_group;
int kestrel_kbd_probe(struct kestrel *k, bool keyboard_only);
void kestrel_kbd_resume(struct kestrel *k);

/* battery.c */
extern const struct attribute_group kestrel_battery_group;
int kestrel_battery_probe(struct kestrel *k);
void kestrel_battery_resume(struct kestrel *k);

#endif
