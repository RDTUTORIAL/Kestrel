// SPDX-License-Identifier: GPL-2.0
#include <stdio.h>
#include <string.h>

#include "encode.h"

static int checks, failures;

#define CHECK_EQ(got, want) do {						\
	unsigned long long _g = (got), _w = (want);				\
	checks++;								\
	if (_g != _w) {								\
		fprintf(stderr, "%s:%d: %s = 0x%llx, want 0x%llx\n",		\
			__FILE__, __LINE__, #got, _g, _w);			\
		failures++;							\
	}									\
} while (0)

#define CHECK_BYTES(got, want, n) do {						\
	checks++;								\
	if (memcmp((got), (want), (n))) {					\
		fprintf(stderr, "%s:%d: %s bytes differ\n",			\
			__FILE__, __LINE__, #got);				\
		failures++;							\
	}									\
} while (0)

static void test_logo(void)
{
	struct kestrel_logo_state s = {
		.color = { 0xff, 0, 0 }, .brightness = 100, .speed = 3,
		.effect = KESTREL_LOGO_STATIC,
	};
	struct kestrel_logo_state p = { 0 };
	const u8 col[] = { 0x00, 0x00, 0x00, 0x00, 0x64, 0x00, 0x00, 0x00 };
	const u8 beh[] = { 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00 };
	const u8 bad[] = { 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00 };

	/* verified: static red, brightness 100 (speed is not sent for static) */
	CHECK_EQ(kestrel_logo_color_arg(&s), 0x640000ff01ULL);
	CHECK_EQ(kestrel_logo_behavior_arg(KESTREL_LOGO_STATIC), 0x10001ULL);

	/* layout from the vendor-app analysis */
	s.color = (struct kestrel_rgb){ 0, 0, 0xff };
	s.brightness = 50;
	s.speed = 2;
	s.effect = KESTREL_LOGO_BREATHING;
	CHECK_EQ(kestrel_logo_color_arg(&s), 0x232ff000001ULL);
	CHECK_EQ(kestrel_logo_behavior_arg(KESTREL_LOGO_NEON), 0x40001ULL);

	/* verified read-back: black, brightness 100 */
	CHECK_EQ(kestrel_logo_parse(col, sizeof(col), beh, sizeof(beh), &p), 0);
	CHECK_EQ(p.color.r | p.color.g | p.color.b, 0);
	CHECK_EQ(p.brightness, 100);
	CHECK_EQ(p.effect, KESTREL_LOGO_STATIC);
	CHECK_EQ(p.speed, 1);
	CHECK_EQ(kestrel_logo_parse(col, sizeof(col), bad, sizeof(bad), &p), -EIO);
	CHECK_EQ(kestrel_logo_parse(col, 4, beh, sizeof(beh), &p), -EIO);
}

static void test_kbd(void)
{
	struct kestrel_kbd_state s = {
		.effect = KESTREL_KBD_STATIC, .speed = 5, .brightness = 100,
		.direction = 1,
	};
	struct kestrel_kbd_state p = { 0 };
	u8 buf[KESTREL_KBD_BUF_LEN];
	const u8 want_static[KESTREL_KBD_BUF_LEN] = {
		0x00, 0x00, 0x64, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0x01,
	};
	const u8 want_wave[KESTREL_KBD_BUF_LEN] = {
		0x03, 0x04, 0x50, 0x00, 0x02, 0x00, 0x00, 0x00, 0x03, 0x01,
	};
	const u8 want_breathing[KESTREL_KBD_BUF_LEN] = {
		0x01, 0x07, 0x50, 0x00, 0x02, 0x0a, 0x14, 0x1e, 0x03, 0x01,
	};
	const u8 want_mask[KESTREL_KBD_BUF_LEN] = {
		0x08, 0x00, 0x00, 0x00, 0x00, 0x0f,
	};
	const u8 out[] = {
		0x00, 0x00, 0x00, 0x64, 0xff, 0x00, 0x00, 0x00,
		0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
	};
	const u8 phn16_boot[KESTREL_KBD_BUF_LEN] = {
		0x00, 0x00, 0x00, 0x64, 0xff,
	};
	const u8 out_breathing[] = {
		0x00, 0x01, 0x05, 0x64, 0xff, 0x01, 0xff, 0x80,
		0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
	};
	u8 out_bad[sizeof(out)];

	/* verified: static, brightness 100 */
	kestrel_kbd_backlight_buf(&s, buf);
	CHECK_BYTES(buf, want_static, sizeof(buf));

	/* layout from the vendor-app analysis */
	s.effect = KESTREL_KBD_WAVE;
	s.speed = 4;
	s.brightness = 80;
	s.direction = 2;
	kestrel_kbd_backlight_buf(&s, buf);
	CHECK_BYTES(buf, want_wave, sizeof(buf));

	s.effect = KESTREL_KBD_BREATHING;
	s.speed = 7;
	s.effect_color = (struct kestrel_rgb){ 10, 20, 30 };
	kestrel_kbd_backlight_buf(&s, buf);
	CHECK_BYTES(buf, want_breathing, sizeof(buf));

	/* verified: zone mask, all four zones */
	kestrel_kbd_zone_mask_buf(0x0f, buf);
	CHECK_BYTES(buf, want_mask, sizeof(buf));

	/* verified: red, green, blue, white on zones 1..4 */
	CHECK_EQ(kestrel_kbd_zone_arg(0, (struct kestrel_rgb){ 0xff, 0, 0 }), 0xff01ULL);
	CHECK_EQ(kestrel_kbd_zone_arg(1, (struct kestrel_rgb){ 0, 0xff, 0 }), 0xff0002ULL);
	CHECK_EQ(kestrel_kbd_zone_arg(2, (struct kestrel_rgb){ 0, 0, 0xff }), 0xff000004ULL);
	CHECK_EQ(kestrel_kbd_zone_arg(3, (struct kestrel_rgb){ 0xff, 0xff, 0xff }), 0xffffff08ULL);

	/* verified read-back after the static write */
	CHECK_EQ(kestrel_kbd_parse(out, sizeof(out), false, &p), 0);
	CHECK_EQ(p.effect, KESTREL_KBD_STATIC);
	CHECK_EQ(p.brightness, 100);
	CHECK_EQ(p.speed, 5);
	CHECK_EQ(p.direction, 1);
	CHECK_EQ(p.effect_color.r, 255);
	CHECK_EQ(p.effect_color.g, 255);
	CHECK_EQ(p.effect_color.b, 255);

	/* verified: breathing with colour 255 128 0 */
	CHECK_EQ(kestrel_kbd_parse(out_breathing, sizeof(out_breathing), false, &p), 0);
	CHECK_EQ(p.effect, KESTREL_KBD_BREATHING);
	CHECK_EQ(p.effect_color.r, 255);
	CHECK_EQ(p.effect_color.g, 128);
	CHECK_EQ(p.effect_color.b, 0);

	/* PHN16-72 V1.10 after boot, before the first RGB write. */
	CHECK_EQ(kestrel_kbd_parse(phn16_boot, sizeof(phn16_boot), true, &p), 0);
	CHECK_EQ(p.effect, KESTREL_KBD_STATIC);
	CHECK_EQ(p.brightness, 100);

	memcpy(out_bad, out, sizeof(out));
	out_bad[9] = 0x00;
	/* Other models still require the marker, even for this exact packet. */
	CHECK_EQ(kestrel_kbd_parse(out_bad, sizeof(out_bad), false, &p), -ENODEV);
	CHECK_EQ(kestrel_kbd_parse(out_bad, 10, true, &p), -ENODEV);
	out_bad[3] = 0;
	CHECK_EQ(kestrel_kbd_parse(out_bad, sizeof(out_bad), true, &p), 0);
	CHECK_EQ(p.brightness, 0);
	out_bad[3] = 101;
	CHECK_EQ(kestrel_kbd_parse(out_bad, sizeof(out_bad), true, &p), -ENODEV);
	out_bad[3] = 50;
	out_bad[9] = 2;
	CHECK_EQ(kestrel_kbd_parse(out_bad, sizeof(out_bad), true, &p), -ENODEV);
	out_bad[9] = 0;
	out_bad[1] = KESTREL_KBD_WAVE;
	CHECK_EQ(kestrel_kbd_parse(out_bad, sizeof(out_bad), true, &p), -ENODEV);
	memset(out_bad, 0, sizeof(out_bad));
	CHECK_EQ(kestrel_kbd_parse(out_bad, sizeof(out_bad), true, &p), -ENODEV);

	memcpy(out_bad, out, sizeof(out));
	out_bad[0] = 0x01;
	CHECK_EQ(kestrel_kbd_parse(out_bad, sizeof(out_bad), false, &p), -EIO);
	CHECK_EQ(kestrel_kbd_parse(out, 9, false, &p), -EIO);
}

/* SMBIOS type 170 as read from /sys/firmware/dmi/entries/170-0/raw on the PHN16-72 */
static const u8 smbios_170[] = {
	0xaa, 0x52, 0x19, 0x00, 0x01, 0x08, 0x00, 0x00, 0xef, 0x00, 0x0b, 0x00, 0x0a, 0x00, 0x03, 0x02,
	0x01, 0x08, 0x41, 0x02, 0x04, 0x00, 0x42, 0x02, 0x20, 0x00, 0x43, 0x02, 0x40, 0x00, 0x44, 0x02,
	0x08, 0x00, 0x45, 0x02, 0x10, 0x00, 0x48, 0x02, 0x01, 0x00, 0x49, 0x02, 0x02, 0x00, 0x61, 0x02,
	0x08, 0x00, 0x62, 0x02, 0x01, 0x00, 0x63, 0x02, 0x02, 0x00, 0x64, 0x02, 0x04, 0x00, 0x81, 0x02,
	0x04, 0x00, 0x83, 0x02, 0x02, 0x00, 0x84, 0x02, 0x08, 0x00, 0x87, 0x02, 0x00, 0x02, 0x88, 0x02,
	0x00, 0x04,
};

static void test_timeout(void)
{
	const u8 off[] = { 0x00, 0x00, 0x08, 0x00, 0x64, 0x00, 0x00, 0x00 };
	const u8 thirty[] = { 0x00, 0x00, 0x08, 0x00, 0x64, 0x1e, 0x00, 0x00 };
	const u8 unset[] = { 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00 };
	const u8 failed[] = { 0x01, 0x00, 0x08, 0x00, 0x64, 0x00, 0x00, 0x00 };
	u8 seconds = 0xaa;
	u8 hk = 0;
	u8 nomatch[sizeof(smbios_170)];

	/* verified */
	CHECK_EQ(kestrel_timeout_get_arg(0x84), 0x88401U);
	CHECK_EQ(kestrel_timeout_set_arg(0x84, 100, 0), 0x6400088402ULL);
	CHECK_EQ(kestrel_timeout_set_arg(0x84, 100, 30), 0x1e6400088402ULL);

	CHECK_EQ(kestrel_timeout_parse(off, sizeof(off), &seconds), 0);
	CHECK_EQ(seconds, 0);
	CHECK_EQ(kestrel_timeout_parse(thirty, sizeof(thirty), &seconds), 0);
	CHECK_EQ(seconds, 30);
	/* verified: before the first write the firmware returns all zeros */
	CHECK_EQ(kestrel_timeout_parse(unset, sizeof(unset), &seconds), -ENODATA);
	CHECK_EQ(kestrel_timeout_parse(failed, sizeof(failed), &seconds), -EIO);
	CHECK_EQ(kestrel_timeout_parse(off, 5, &seconds), -EIO);

	/* key 0x61 also has bitmap 0x0008 but is outside 0x81..0x9f */
	CHECK_EQ(kestrel_find_kbd_hotkey(smbios_170, sizeof(smbios_170), &hk), 0);
	CHECK_EQ(hk, 0x84);
	CHECK_EQ(kestrel_find_kbd_hotkey(smbios_170, 10, &hk), -EINVAL);
	memcpy(nomatch, smbios_170, sizeof(nomatch));
	nomatch[0x48] = 0x00;	/* bitmap of key 0x84 */
	CHECK_EQ(kestrel_find_kbd_hotkey(nomatch, sizeof(nomatch), &hk), -ENOENT);
}

static void test_battery(void)
{
	u8 q[4], set[8];
	const u8 want_q[4] = { 0x01, 0x01, 0x00, 0x00 };
	const u8 want_on[8] = { 0x01, 0x01, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00 };
	const u8 want_cal_off[8] = { 0x01, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00 };
	const u8 status_off[] = { 0x03, 0x00, 0x00, 0x00, 0x00, 0xff, 0x00, 0x00 };
	const u8 status_on[] = { 0x03, 0x00, 0x00, 0x01, 0x00, 0xff, 0x00, 0x00 };
	const u8 status_cal[] = { 0x03, 0x00, 0x00, 0x00, 0x01, 0xff, 0x00, 0x00 };
	const u8 status_err[] = { 0x03, 0x01, 0x00, 0x00, 0x00, 0xff, 0x00, 0x00 };
	const u8 set_ok[] = { 0x00, 0x00, 0x00, 0x00 };
	const u8 set_err[] = { 0x00, 0x01, 0x00, 0x00 };
	struct kestrel_batt_status st;

	/* verified */
	kestrel_batt_query_buf(q);
	CHECK_BYTES(q, want_q, sizeof(q));
	kestrel_batt_set_buf(KESTREL_BATT_LIMIT, true, set);
	CHECK_BYTES(set, want_on, sizeof(set));
	/* vendor-app layout */
	kestrel_batt_set_buf(KESTREL_BATT_CALIBRATION, false, set);
	CHECK_BYTES(set, want_cal_off, sizeof(set));

	CHECK_EQ(kestrel_batt_parse(status_off, sizeof(status_off), &st), 0);
	CHECK_EQ(st.functions, 0x03);
	CHECK_EQ(st.limit_on, 0);
	CHECK_EQ(st.calibrating, 0);
	CHECK_EQ(kestrel_batt_parse(status_on, sizeof(status_on), &st), 0);
	CHECK_EQ(st.limit_on, 1);
	CHECK_EQ(kestrel_batt_parse(status_cal, sizeof(status_cal), &st), 0);
	CHECK_EQ(st.calibrating, 1);
	CHECK_EQ(kestrel_batt_parse(status_err, sizeof(status_err), &st), -EIO);
	CHECK_EQ(kestrel_batt_parse(status_off, 4, &st), -EIO);

	CHECK_EQ(kestrel_batt_set_ok(set_ok, sizeof(set_ok)), 1);
	CHECK_EQ(kestrel_batt_set_ok(set_err, sizeof(set_err)), 0);
	CHECK_EQ(kestrel_batt_set_ok(set_ok, 1), 0);
}

static void test_usb(void)
{
	const u8 got[] = { 0x00, 0x0f, 0x1e };
	const u8 got_err[] = { 0x01, 0x0f, 0x1e };
	u8 limit = 0;

	CHECK_EQ(kestrel_usb_set_arg(30), 0x1e0f04ULL);
	CHECK_EQ(kestrel_usb_set_arg(0), 0x0f04ULL);
	/* verified read */
	CHECK_EQ(kestrel_usb_parse(got, sizeof(got), &limit), 0);
	CHECK_EQ(limit, 30);
	CHECK_EQ(kestrel_usb_parse(got_err, sizeof(got_err), &limit), -EIO);
	CHECK_EQ(kestrel_usb_parse(got, 2, &limit), -EIO);
	CHECK_EQ(kestrel_usb_limit_valid(0), 0);
	CHECK_EQ(kestrel_usb_limit_valid(20), 1);
	CHECK_EQ(kestrel_usb_limit_valid(25), 0);
}

int main(void)
{
	test_logo();
	test_kbd();
	test_timeout();
	test_battery();
	test_usb();
	printf("%d checks, %d failures\n", checks, failures);
	return failures ? 1 : 0;
}
