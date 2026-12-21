// SPDX-License-Identifier: GPL-2.0
#include <linux/dmi.h>
#include <linux/kernel.h>
#include <linux/kstrtox.h>
#include <linux/string.h>
#include <linux/sysfs.h>

#include "kestrel.h"

static const char * const kbd_effect_names[] = {
	"static", "breathing", "neon", "wave",
	"shifting", "zoom", "meteor", "twinkling",
};

static const char * const kbd_direction_names[] = { "right", "left", "up", "down" };
static const char * const kbd_zone_names[KESTREL_KBD_ZONES] = {
	"kestrel::kbd_zone1", "kestrel::kbd_zone2",
	"kestrel::kbd_zone3", "kestrel::kbd_zone4",
};

static int kbd_send_zone(struct kestrel *k, unsigned int zone, struct kestrel_rgb c)
{
	u64 arg = kestrel_kbd_zone_arg(zone, c);

	return kestrel_wmi_set(k, KESTREL_GUID_GAMING, KESTREL_M_SET_RGBKB,
			       &arg, sizeof(arg));
}

/* Full verified sequence: zone mask, backlight mode, then known zone colours. */
static int kbd_send(struct kestrel *k, const struct kestrel_kbd_state *s)
{
	u8 buf[KESTREL_KBD_BUF_LEN];
	unsigned int z;
	int ret;

	kestrel_kbd_zone_mask_buf(0x0f, buf);
	ret = kestrel_wmi_set(k, KESTREL_GUID_GAMING, KESTREL_M_SET_LED,
			      buf, sizeof(buf));
	if (ret)
		return ret;
	kestrel_kbd_backlight_buf(s, buf);
	ret = kestrel_wmi_set(k, KESTREL_GUID_GAMING, KESTREL_M_SET_KBBL,
			      buf, sizeof(buf));
	if (ret || s->effect != KESTREL_KBD_STATIC)
		return ret;
	for (z = 0; z < KESTREL_KBD_ZONES; z++) {
		if (!(s->zone_known & BIT(z)))
			continue;
		ret = kbd_send_zone(k, z, s->zone[z]);
		if (ret)
			return ret;
	}
	return 0;
}

/* Caller holds k->lock. The cache changes only if the firmware accepted it. */
static int kbd_commit(struct kestrel *k, const struct kestrel_kbd_state *next)
{
	int ret = kbd_send(k, next);

	if (ret)
		return ret;
	k->kbd = *next;
	k->kbd_touched = true;
	return 0;
}

static int kbd_bl_set(struct led_classdev *cdev, enum led_brightness b)
{
	struct kestrel *k = container_of(cdev, struct kestrel, kbd_bl);
	struct kestrel_kbd_state next;

	guard(mutex)(&k->lock);
	next = k->kbd;
	next.brightness = b;
	return kbd_commit(k, &next);
}

static int kbd_zone_set(struct led_classdev *cdev, enum led_brightness b)
{
	struct led_classdev_mc *mc = lcdev_to_mccdev(cdev);
	struct kestrel_zone *zone = container_of(mc, struct kestrel_zone, mc);
	struct kestrel *k = zone->k;
	struct kestrel_kbd_state next;
	struct kestrel_rgb c;
	int ret;

	led_mc_calc_color_components(mc, b);
	c.r = mc->subled_info[0].brightness;
	c.g = mc->subled_info[1].brightness;
	c.b = mc->subled_info[2].brightness;

	guard(mutex)(&k->lock);
	next = k->kbd;
	next.zone[zone->index] = c;
	next.zone_known |= BIT(zone->index);

	if (k->kbd.effect == KESTREL_KBD_STATIC) {
		ret = kbd_send_zone(k, zone->index, c);
		if (ret)
			return ret;
		k->kbd = next;
		k->kbd_touched = true;
		return 0;
	}
	next.effect = KESTREL_KBD_STATIC;
	return kbd_commit(k, &next);
}

static ssize_t kbd_effect_show(struct device *dev,
			       struct device_attribute *attr, char *buf)
{
	struct kestrel *k = dev_get_drvdata(dev);

	guard(mutex)(&k->lock);
	return kestrel_show_choice(buf, kbd_effect_names,
				   ARRAY_SIZE(kbd_effect_names), k->kbd.effect);
}

static ssize_t kbd_effect_store(struct device *dev,
				struct device_attribute *attr,
				const char *buf, size_t count)
{
	struct kestrel *k = dev_get_drvdata(dev);
	struct kestrel_kbd_state next;
	int i, ret;

	i = sysfs_match_string(kbd_effect_names, buf);
	if (i < 0)
		return i;

	guard(mutex)(&k->lock);
	next = k->kbd;
	next.effect = i;
	ret = kbd_commit(k, &next);
	return ret ? ret : count;
}
static DEVICE_ATTR_RW(kbd_effect);

static ssize_t kbd_speed_show(struct device *dev,
			      struct device_attribute *attr, char *buf)
{
	struct kestrel *k = dev_get_drvdata(dev);

	guard(mutex)(&k->lock);
	return sysfs_emit(buf, "%u\n", k->kbd.speed);
}

static ssize_t kbd_speed_store(struct device *dev,
			       struct device_attribute *attr,
			       const char *buf, size_t count)
{
	struct kestrel *k = dev_get_drvdata(dev);
	struct kestrel_kbd_state next;
	u8 speed;
	int ret;

	ret = kstrtou8(buf, 10, &speed);
	if (ret)
		return ret;
	if (speed < 1 || speed > 9)
		return -EINVAL;

	guard(mutex)(&k->lock);
	next = k->kbd;
	next.speed = speed;
	ret = kbd_commit(k, &next);
	return ret ? ret : count;
}
static DEVICE_ATTR_RW(kbd_speed);

static ssize_t kbd_direction_show(struct device *dev,
				  struct device_attribute *attr, char *buf)
{
	struct kestrel *k = dev_get_drvdata(dev);

	guard(mutex)(&k->lock);
	return kestrel_show_choice(buf, kbd_direction_names,
				   ARRAY_SIZE(kbd_direction_names),
				   k->kbd.direction - 1);
}

static ssize_t kbd_direction_store(struct device *dev,
				   struct device_attribute *attr,
				   const char *buf, size_t count)
{
	struct kestrel *k = dev_get_drvdata(dev);
	struct kestrel_kbd_state next;
	int i, ret;

	i = sysfs_match_string(kbd_direction_names, buf);
	if (i < 0)
		return i;

	guard(mutex)(&k->lock);
	next = k->kbd;
	next.direction = i + 1;
	ret = kbd_commit(k, &next);
	return ret ? ret : count;
}
static DEVICE_ATTR_RW(kbd_direction);

static ssize_t kbd_effect_color_show(struct device *dev,
				     struct device_attribute *attr, char *buf)
{
	struct kestrel *k = dev_get_drvdata(dev);
	struct kestrel_rgb c;

	guard(mutex)(&k->lock);
	c = k->kbd.effect_color;
	return sysfs_emit(buf, "%u %u %u\n", c.r, c.g, c.b);
}

static ssize_t kbd_effect_color_store(struct device *dev,
				      struct device_attribute *attr,
				      const char *buf, size_t count)
{
	struct kestrel *k = dev_get_drvdata(dev);
	struct kestrel_kbd_state next;
	unsigned int r, g, b;
	int ret;

	if (sscanf(buf, "%u %u %u", &r, &g, &b) != 3 || r > 255 || g > 255 || b > 255)
		return -EINVAL;

	guard(mutex)(&k->lock);
	next = k->kbd;
	next.effect_color = (struct kestrel_rgb){ r, g, b };
	ret = kbd_commit(k, &next);
	return ret ? ret : count;
}
static DEVICE_ATTR_RW(kbd_effect_color);

/* Hotkey changes move the firmware brightness behind our back; refresh it. */
static void kbd_read_brightness(struct kestrel *k)
{
	u64 arg = 1;
	u8 out[16];
	size_t len = sizeof(out);

	if (!(k->caps & KESTREL_CAP_KBD_RGB))
		return;
	if (kestrel_wmi_call(k, KESTREL_GUID_GAMING, KESTREL_M_GET_KBBL,
			     &arg, sizeof(arg), out, &len))
		return;
	if (len < 4 || out[0])
		return;
	k->kbd.brightness = min_t(u8, out[3], 100);
	k->kbd_bl.brightness = k->kbd.brightness;
}

static int kbd_timeout_send(struct kestrel *k, u8 seconds)
{
	u64 arg;

	kbd_read_brightness(k);
	arg = kestrel_timeout_set_arg(k->hotkey, k->kbd.brightness, seconds);

	return kestrel_wmi_set(k, KESTREL_GUID_APGE, KESTREL_M_APGE_SET,
			       &arg, sizeof(arg));
}

static ssize_t kbd_timeout_show(struct device *dev,
				struct device_attribute *attr, char *buf)
{
	struct kestrel *k = dev_get_drvdata(dev);

	guard(mutex)(&k->lock);
	return sysfs_emit(buf, "%u\n", k->kbd_timeout);
}

static ssize_t kbd_timeout_store(struct device *dev,
				 struct device_attribute *attr,
				 const char *buf, size_t count)
{
	struct kestrel *k = dev_get_drvdata(dev);
	u8 seconds;
	int ret;

	ret = kstrtou8(buf, 10, &seconds);
	if (ret)
		return ret;
	if (seconds != 0 && seconds != 30)
		return -EINVAL;

	guard(mutex)(&k->lock);
	ret = kbd_timeout_send(k, seconds);
	if (ret)
		return ret;
	k->kbd_timeout = seconds;
	k->timeout_touched = true;
	return count;
}
static DEVICE_ATTR_RW(kbd_timeout);

static struct attribute *kbd_attrs[] = {
	&dev_attr_kbd_effect.attr,
	&dev_attr_kbd_speed.attr,
	&dev_attr_kbd_direction.attr,
	&dev_attr_kbd_effect_color.attr,
	&dev_attr_kbd_timeout.attr,
	NULL
};

static umode_t kbd_visible(struct kobject *kobj, struct attribute *attr, int n)
{
	struct kestrel *k = dev_get_drvdata(kobj_to_dev(kobj));
	unsigned long need = attr == &dev_attr_kbd_timeout.attr ?
			     KESTREL_CAP_KBD_TIMEOUT : KESTREL_CAP_KBD_RGB;

	return k->caps & need ? attr->mode : 0;
}

const struct attribute_group kestrel_kbd_group = {
	.attrs = kbd_attrs,
	.is_visible = kbd_visible,
};

static void kbd_dmi_decode(const struct dmi_header *h, void *data)
{
	struct kestrel *k = data;
	u8 hk;

	if (h->type != 170 || k->hotkey)
		return;
	if (!kestrel_find_kbd_hotkey((const u8 *)h, h->length, &hk))
		k->hotkey = hk;
}

static void kbd_probe_timeout(struct kestrel *k)
{
	u32 arg;
	u8 out[8], seconds;
	size_t len = sizeof(out);
	int ret;

	if (dmi_walk(kbd_dmi_decode, k) || !k->hotkey)
		return;
	arg = kestrel_timeout_get_arg(k->hotkey);
	if (kestrel_wmi_call(k, KESTREL_GUID_APGE, KESTREL_M_APGE_GET,
			     &arg, sizeof(arg), out, &len))
		return;
	ret = kestrel_timeout_parse(out, len, &seconds);
	if (ret == -ENODATA)
		seconds = KESTREL_TIMEOUT_DEFAULT;
	else if (ret)
		return;
	k->kbd_timeout = seconds;
	k->caps |= KESTREL_CAP_KBD_TIMEOUT;
}

static int kbd_probe_rgb(struct kestrel *k)
{
	u64 arg = 1;
	u8 out[16];
	size_t len = sizeof(out);
	unsigned int z, i;
	int ret;

	if (kestrel_wmi_call(k, KESTREL_GUID_GAMING, KESTREL_M_GET_KBBL,
			     &arg, sizeof(arg), out, &len))
		return 0;
	if (kestrel_kbd_parse(out, len,
			      dmi_match(DMI_PRODUCT_NAME, "Predator PHN16-72"),
			      &k->kbd))
		return 0;
	k->caps |= KESTREL_CAP_KBD_RGB;

	k->kbd_bl.name = "kestrel::" LED_FUNCTION_KBD_BACKLIGHT;
	k->kbd_bl.max_brightness = 100;
	k->kbd_bl.brightness = k->kbd.brightness;
	k->kbd_bl.brightness_set_blocking = kbd_bl_set;
	k->kbd_bl.flags |= LED_RETAIN_AT_SHUTDOWN;
	ret = devm_led_classdev_register(k->dev, &k->kbd_bl);
	if (ret)
		return ret;

	for (z = 0; z < KESTREL_KBD_ZONES; z++) {
		struct kestrel_zone *zone = &k->zones[z];

		zone->k = k;
		zone->index = z;
		zone->sub[0].color_index = LED_COLOR_ID_RED;
		zone->sub[1].color_index = LED_COLOR_ID_GREEN;
		zone->sub[2].color_index = LED_COLOR_ID_BLUE;
		for (i = 0; i < 3; i++)
			zone->sub[i].channel = i;
		zone->mc.num_colors = 3;
		zone->mc.subled_info = zone->sub;
		zone->mc.led_cdev.name = kbd_zone_names[z];
		zone->mc.led_cdev.max_brightness = 255;
		zone->mc.led_cdev.brightness = 255;
		zone->mc.led_cdev.brightness_set_blocking = kbd_zone_set;
		zone->mc.led_cdev.flags |= LED_RETAIN_AT_SHUTDOWN;
		ret = devm_led_classdev_multicolor_register(k->dev, &zone->mc);
		if (ret)
			return ret;
	}
	return 0;
}

int kestrel_kbd_probe(struct kestrel *k, bool keyboard_only)
{
	k->kbd.brightness = 100;
	k->kbd.speed = 5;
	k->kbd.direction = 1;
	if (!keyboard_only)
		kbd_probe_timeout(k);
	return kbd_probe_rgb(k);
}

void kestrel_kbd_resume(struct kestrel *k)
{
	if (k->kbd_touched && kbd_send(k, &k->kbd))
		dev_warn(k->dev, "could not restore keyboard lighting after resume\n");
	if (k->timeout_touched && kbd_timeout_send(k, k->kbd_timeout))
		dev_warn(k->dev, "could not restore the keyboard timeout after resume\n");
}
