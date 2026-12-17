// SPDX-License-Identifier: GPL-2.0
#include <linux/kernel.h>
#include <linux/kstrtox.h>
#include <linux/string.h>
#include <linux/sysfs.h>

#include "kestrel.h"

static const char * const logo_effect_names[] = { "static", "breathing", "neon" };
static const u8 logo_effect_values[] = {
	KESTREL_LOGO_STATIC, KESTREL_LOGO_BREATHING, KESTREL_LOGO_NEON,
};

static int logo_send(struct kestrel *k, const struct kestrel_logo_state *s)
{
	u64 arg = kestrel_logo_color_arg(s);
	int ret;

	ret = kestrel_wmi_set(k, KESTREL_GUID_GAMING, KESTREL_M_SET_LED_COLOR,
			      &arg, sizeof(arg));
	if (ret)
		return ret;
	arg = kestrel_logo_behavior_arg(s->effect);
	return kestrel_wmi_set(k, KESTREL_GUID_GAMING, KESTREL_M_SET_LED_BEHAVIOR,
			       &arg, sizeof(arg));
}

/* Caller holds k->lock. The cache changes only if the firmware accepted it. */
static int logo_commit(struct kestrel *k, const struct kestrel_logo_state *next)
{
	int ret = logo_send(k, next);

	if (ret)
		return ret;
	k->logo = *next;
	k->logo_touched = true;
	return 0;
}

static int logo_led_set(struct led_classdev *cdev, enum led_brightness b)
{
	struct led_classdev_mc *mc = lcdev_to_mccdev(cdev);
	struct kestrel *k = container_of(mc, struct kestrel, logo_mc);
	struct kestrel_logo_state next;

	guard(mutex)(&k->lock);
	next = k->logo;
	next.color.r = mc->subled_info[0].intensity;
	next.color.g = mc->subled_info[1].intensity;
	next.color.b = mc->subled_info[2].intensity;
	next.brightness = b;
	return logo_commit(k, &next);
}

static ssize_t logo_effect_show(struct device *dev,
				struct device_attribute *attr, char *buf)
{
	struct kestrel *k = dev_get_drvdata(dev);
	size_t i, active = 0;

	guard(mutex)(&k->lock);
	for (i = 0; i < ARRAY_SIZE(logo_effect_values); i++)
		if (logo_effect_values[i] == k->logo.effect)
			active = i;
	return kestrel_show_choice(buf, logo_effect_names,
				   ARRAY_SIZE(logo_effect_names), active);
}

static ssize_t logo_effect_store(struct device *dev,
				 struct device_attribute *attr,
				 const char *buf, size_t count)
{
	struct kestrel *k = dev_get_drvdata(dev);
	struct kestrel_logo_state next;
	int i, ret;

	i = sysfs_match_string(logo_effect_names, buf);
	if (i < 0)
		return i;

	guard(mutex)(&k->lock);
	next = k->logo;
	next.effect = logo_effect_values[i];
	ret = logo_commit(k, &next);
	return ret ? ret : count;
}
static DEVICE_ATTR_RW(logo_effect);

static ssize_t logo_speed_show(struct device *dev,
			       struct device_attribute *attr, char *buf)
{
	struct kestrel *k = dev_get_drvdata(dev);

	guard(mutex)(&k->lock);
	return sysfs_emit(buf, "%u\n", k->logo.speed);
}

static ssize_t logo_speed_store(struct device *dev,
				struct device_attribute *attr,
				const char *buf, size_t count)
{
	struct kestrel *k = dev_get_drvdata(dev);
	struct kestrel_logo_state next;
	u8 speed;
	int ret;

	ret = kstrtou8(buf, 10, &speed);
	if (ret)
		return ret;
	if (speed < 1 || speed > 5)
		return -EINVAL;

	guard(mutex)(&k->lock);
	next = k->logo;
	next.speed = speed;
	ret = logo_commit(k, &next);
	return ret ? ret : count;
}
static DEVICE_ATTR_RW(logo_speed);

static struct attribute *logo_attrs[] = {
	&dev_attr_logo_effect.attr,
	&dev_attr_logo_speed.attr,
	NULL
};

static umode_t logo_visible(struct kobject *kobj, struct attribute *attr, int n)
{
	struct kestrel *k = dev_get_drvdata(kobj_to_dev(kobj));

	return k->caps & KESTREL_CAP_LOGO ? attr->mode : 0;
}

const struct attribute_group kestrel_logo_group = {
	.attrs = logo_attrs,
	.is_visible = logo_visible,
};

int kestrel_logo_probe(struct kestrel *k)
{
	u64 arg = 1;
	u8 beh[8], col[8];
	size_t blen = sizeof(beh), clen = sizeof(col);
	unsigned int i;

	if (kestrel_wmi_call(k, KESTREL_GUID_GAMING, KESTREL_M_GET_LED_BEHAVIOR,
			     &arg, sizeof(arg), beh, &blen))
		return 0;
	if (kestrel_wmi_call(k, KESTREL_GUID_GAMING, KESTREL_M_GET_LED_COLOR,
			     &arg, sizeof(arg), col, &clen))
		return 0;
	if (kestrel_logo_parse(col, clen, beh, blen, &k->logo))
		return 0;
	k->caps |= KESTREL_CAP_LOGO;

	k->logo_sub[0].color_index = LED_COLOR_ID_RED;
	k->logo_sub[0].intensity = k->logo.color.r;
	k->logo_sub[1].color_index = LED_COLOR_ID_GREEN;
	k->logo_sub[1].intensity = k->logo.color.g;
	k->logo_sub[2].color_index = LED_COLOR_ID_BLUE;
	k->logo_sub[2].intensity = k->logo.color.b;
	for (i = 0; i < 3; i++) {
		k->logo_sub[i].channel = i;
#ifdef KESTREL_HAS_MAX_INTENSITY
		k->logo_sub[i].max_intensity = 255;
#endif
	}

	k->logo_mc.num_colors = 3;
	k->logo_mc.subled_info = k->logo_sub;
	k->logo_mc.led_cdev.name = "kestrel::logo";
	k->logo_mc.led_cdev.max_brightness = 100;
	k->logo_mc.led_cdev.brightness = k->logo.brightness;
	k->logo_mc.led_cdev.brightness_set_blocking = logo_led_set;
	k->logo_mc.led_cdev.flags |= LED_RETAIN_AT_SHUTDOWN;
	return devm_led_classdev_multicolor_register(k->dev, &k->logo_mc);
}

void kestrel_logo_resume(struct kestrel *k)
{
	if (k->logo_touched && logo_send(k, &k->logo))
		dev_warn(k->dev, "could not restore the lid logo after resume\n");
}
