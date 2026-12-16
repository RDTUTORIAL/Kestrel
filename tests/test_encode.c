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
	CHECK_EQ(kestrel_kbd_parse(out, sizeof(out), &p), 0);
	CHECK_EQ(p.effect, KESTREL_KBD_STATIC);
	CHECK_EQ(p.brightness, 100);
	CHECK_EQ(p.speed, 5);
	CHECK_EQ(p.direction, 1);

	memcpy(out_bad, out, sizeof(out));
	out_bad[9] = 0x00;
	CHECK_EQ(kestrel_kbd_parse(out_bad, sizeof(out_bad), &p), -ENODEV);
	memcpy(out_bad, out, sizeof(out));
	out_bad[0] = 0x01;
	CHECK_EQ(kestrel_kbd_parse(out_bad, sizeof(out_bad), &p), -EIO);
	CHECK_EQ(kestrel_kbd_parse(out, 9, &p), -EIO);
}

int main(void)
{
	test_logo();
	test_kbd();
	printf("%d checks, %d failures\n", checks, failures);
	return failures ? 1 : 0;
}
