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

int kestrel_kbd_parse(const u8 *out, size_t len, bool phn16_72,
		      struct kestrel_kbd_state *s)
{
	if (len < 10 || out[0])
		return -EIO;
	if (out[9] != 0x03) {
		/* PHN16-72 V1.10 may omit the marker in its static boot state. */
		static const u8 boot_tail[KESTREL_KBD_BUF_LEN - 4] = { 0xff };

		if (!phn16_72 || len != KESTREL_KBD_BUF_LEN ||
		    out[1] != KESTREL_KBD_STATIC || out[2] || out[3] > 100 ||
		    memcmp(out + 4, boot_tail, sizeof(boot_tail)))
			return -ENODEV;
	}
	if (out[1] > KESTREL_KBD_EFFECT_MAX)
		return -EIO;

	s->effect = out[1];
	s->speed = (out[2] >= 1 && out[2] <= 9) ? out[2] : 5;
	s->brightness = out[3] > 100 ? 100 : out[3];
	s->direction = (out[5] >= 1 && out[5] <= 4) ? out[5] : 1;
	if (out[6] || out[7] || out[8])
		s->effect_color = (struct kestrel_rgb){ out[6], out[7], out[8] };
	else
		s->effect_color = (struct kestrel_rgb){ 255, 255, 255 };
	return 0;
}

u32 kestrel_timeout_get_arg(u8 hotkey)
{
	return 0x00080001U | (u32)hotkey << 8;
}

u64 kestrel_timeout_set_arg(u8 hotkey, u8 brightness, u8 seconds)
{
	return 0x02 |
	       (u64)hotkey << 8 |
	       (u64)0x08 << 16 |
	       (u64)brightness << 32 |
	       (u64)seconds << 40;
}

int kestrel_timeout_parse(const u8 *out, size_t len, u8 *seconds)
{
	u16 mask;

	if (len < 6 || out[0])
		return -EIO;
	mask = out[2] | (u16)out[3] << 8;
	if (!(mask & 0x0008))
		return -ENODATA;
	*seconds = out[5];
	return 0;
}

int kestrel_find_kbd_hotkey(const u8 *raw, size_t len, u8 *hotkey)
{
	size_t end, off;

	if (len < 14 || raw[0] != 170)
		return -EINVAL;
	end = raw[1] < len ? raw[1] : len;
	for (off = 14; off + 4 <= end; off += 4) {
		u8 key = raw[off];
		u16 bitmap = raw[off + 2] | (u16)raw[off + 3] << 8;

		if (bitmap == 0x0008 && key >= 0x81 && key <= 0x9f) {
			*hotkey = key;
			return 0;
		}
	}
	return -ENOENT;
}

void kestrel_batt_query_buf(u8 buf[4])
{
	buf[0] = 1;	/* battery 1 */
	buf[1] = 1;	/* function query */
	buf[2] = 0;
	buf[3] = 0;
}

void kestrel_batt_set_buf(u8 mask, bool on, u8 buf[8])
{
	memset(buf, 0, 8);
	buf[0] = 1;
	buf[1] = mask;
	buf[2] = on ? 1 : 0;
}

int kestrel_batt_parse(const u8 *out, size_t len, struct kestrel_batt_status *st)
{
	if (len < 5 || out[1] || out[2])
		return -EIO;
	st->functions = out[0];
	st->limit_on = out[3] == 1;
	st->calibrating = out[4] == 1;
	return 0;
}

bool kestrel_batt_set_ok(const u8 *out, size_t len)
{
	return len >= 2 && !out[0] && !out[1];
}

u64 kestrel_usb_set_arg(u8 limit)
{
	return 0x04 | (u64)0x0f << 8 | (u64)limit << 16;
}

int kestrel_usb_parse(const u8 *out, size_t len, u8 *limit)
{
	if (len < 3 || out[0])
		return -EIO;
	*limit = out[2];
	return 0;
}

bool kestrel_usb_limit_valid(unsigned int limit)
{
	return limit == 10 || limit == 20 || limit == 30;
}
