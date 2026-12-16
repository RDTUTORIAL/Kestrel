// SPDX-License-Identifier: GPL-2.0
#include "encode.h"

#ifdef __KERNEL__
#include <linux/string.h>
#else
#include <string.h>
#endif

u64 kestrel_logo_color_arg(const struct kestrel_logo_state *s)
{
	u8 speed = s->effect == KESTREL_LOGO_STATIC ? 0 : s->speed;

	return 0x01 |
	       (u64)s->color.r << 8 |
	       (u64)s->color.g << 16 |
	       (u64)s->color.b << 24 |
	       (u64)s->brightness << 32 |
	       (u64)speed << 40;
}

u64 kestrel_logo_behavior_arg(u8 effect)
{
	return 0x01 | (u64)effect << 16;
}

int kestrel_logo_parse(const u8 *color_out, size_t color_len,
		       const u8 *behavior_out, size_t behavior_len,
		       struct kestrel_logo_state *s)
{
	u8 effect;

	if (color_len < 5 || color_out[0] || behavior_len < 2 || behavior_out[0])
		return -EIO;

	s->color.r = color_out[1];
	s->color.g = color_out[2];
	s->color.b = color_out[3];
	s->brightness = color_out[4] > 100 ? 100 : color_out[4];
	s->speed = 1;
	if (color_len >= 6 && color_out[5] >= 1 && color_out[5] <= 5)
		s->speed = color_out[5];

	effect = behavior_out[1];
	if (effect != KESTREL_LOGO_BREATHING && effect != KESTREL_LOGO_NEON)
		effect = KESTREL_LOGO_STATIC;
	s->effect = effect;
	return 0;
}

void kestrel_kbd_backlight_buf(const struct kestrel_kbd_state *s,
			       u8 buf[KESTREL_KBD_BUF_LEN])
{
	bool dynamic = s->effect != KESTREL_KBD_STATIC;

	memset(buf, 0, KESTREL_KBD_BUF_LEN);
	buf[0] = s->effect;
	buf[1] = dynamic ? s->speed : 0;
	buf[2] = s->brightness;
	buf[4] = dynamic ? s->direction : 0;
	if (dynamic) {
		buf[5] = s->effect_color.r;
		buf[6] = s->effect_color.g;
		buf[7] = s->effect_color.b;
	}
	buf[8] = 0x03;
	buf[9] = 0x01;		/* device 1 = keyboard */
}

void kestrel_kbd_zone_mask_buf(u8 mask, u8 buf[KESTREL_KBD_BUF_LEN])
{
	memset(buf, 0, KESTREL_KBD_BUF_LEN);
	buf[0] = 0x08;		/* keyboard */
	buf[5] = mask;
}

u64 kestrel_kbd_zone_arg(unsigned int zone, struct kestrel_rgb c)
{
	return (u64)(1u << zone) |
	       (u64)c.r << 8 |
	       (u64)c.g << 16 |
	       (u64)c.b << 24;
}

int kestrel_kbd_parse(const u8 *out, size_t len, struct kestrel_kbd_state *s)
{
	if (len < 10 || out[0])
		return -EIO;
	if (out[9] != 0x03)
		return -ENODEV;
	if (out[1] > KESTREL_KBD_EFFECT_MAX)
		return -EIO;

	s->effect = out[1];
	s->speed = (out[2] >= 1 && out[2] <= 9) ? out[2] : 5;
	s->brightness = out[3] > 100 ? 100 : out[3];
	s->direction = (out[5] >= 1 && out[5] <= 4) ? out[5] : 1;
	return 0;
}
