// SPDX-License-Identifier: GPL-2.0
#include <linux/kstrtox.h>
#include <linux/string.h>
#include <linux/sysfs.h>

#include "kestrel.h"

static int batt_read(struct kestrel *k, struct kestrel_batt_status *st)
{
	u8 in[4], out[8];
	size_t len = sizeof(out);
	int ret;

	kestrel_batt_query_buf(in);
	ret = kestrel_wmi_call(k, KESTREL_GUID_BATT, KESTREL_M_BATT_GET,
			       in, sizeof(in), out, &len);
	if (ret)
		return ret;
	return kestrel_batt_parse(out, len, st);
}

static int batt_set(struct kestrel *k, u8 mask, bool on)
{
	u8 in[8], out[4];
	size_t len = sizeof(out);
	int ret;

	kestrel_batt_set_buf(mask, on, in);
	ret = kestrel_wmi_call(k, KESTREL_GUID_BATT, KESTREL_M_BATT_SET,
			       in, sizeof(in), out, &len);
	if (ret)
		return ret;
	if (!kestrel_batt_set_ok(out, len)) {
		dev_warn_ratelimited(k->dev, "battery function 0x%x rejected\n", mask);
		return -EIO;
	}
	return 0;
}

#ifdef KESTREL_HAS_POWER_SUPPLY_EXT
static const enum power_supply_property batt_props[] = {
	POWER_SUPPLY_PROP_CHARGE_CONTROL_END_THRESHOLD,
};

static int batt_get_property(struct power_supply *psy,
			     const struct power_supply_ext *ext, void *data,
			     enum power_supply_property psp,
			     union power_supply_propval *val)
{
	struct kestrel *k = data;
	struct kestrel_batt_status st;
	int ret;

	if (psp != POWER_SUPPLY_PROP_CHARGE_CONTROL_END_THRESHOLD)
		return -EINVAL;

	guard(mutex)(&k->lock);
	ret = batt_read(k, &st);
	if (ret)
		return ret;
	val->intval = st.limit_on ? 80 : 100;
	return 0;
}

static int batt_set_property(struct power_supply *psy,
			     const struct power_supply_ext *ext, void *data,
			     enum power_supply_property psp,
			     const union power_supply_propval *val)
{
	struct kestrel *k = data;
	bool on;
	int ret;

	if (psp != POWER_SUPPLY_PROP_CHARGE_CONTROL_END_THRESHOLD)
		return -EINVAL;
	if (val->intval != 80 && val->intval != 100)
		return -EINVAL;
	on = val->intval == 80;

	guard(mutex)(&k->lock);
	ret = batt_set(k, KESTREL_BATT_LIMIT, on);
	if (ret)
		return ret;
	k->charge_limit = on;
	k->charge_touched = true;
	return 0;
}

static int batt_writeable(struct power_supply *psy,
			  const struct power_supply_ext *ext, void *data,
			  enum power_supply_property psp)
{
	return psp == POWER_SUPPLY_PROP_CHARGE_CONTROL_END_THRESHOLD;
}

static const struct power_supply_ext kestrel_batt_ext = {
	.name = "kestrel-wmi",
	.properties = batt_props,
	.num_properties = ARRAY_SIZE(batt_props),
	.get_property = batt_get_property,
	.set_property = batt_set_property,
	.property_is_writeable = batt_writeable,
};

static int batt_add(struct power_supply *psy, struct acpi_battery_hook *hook)
{
	struct kestrel *k = container_of(hook, struct kestrel, batt_hook);
	int ret;

	if (k->battery || strncmp(psy->desc->name, "BAT", 3))
		return 0;
	ret = power_supply_register_extension(psy, &kestrel_batt_ext, k->dev, k);
	if (ret)
		return ret;
	k->battery = psy;
	return 0;
}

static int batt_remove(struct power_supply *psy, struct acpi_battery_hook *hook)
{
	struct kestrel *k = container_of(hook, struct kestrel, batt_hook);

	if (psy != k->battery)
		return 0;
	power_supply_unregister_extension(psy, &kestrel_batt_ext);
	k->battery = NULL;
	return 0;
}

#endif

static ssize_t battery_calibration_show(struct device *dev,
					struct device_attribute *attr, char *buf)
{
	struct kestrel *k = dev_get_drvdata(dev);
	struct kestrel_batt_status st;
	int ret;

	guard(mutex)(&k->lock);
	ret = batt_read(k, &st);
	if (ret)
		return ret;
	return sysfs_emit(buf, "%d\n", st.calibrating);
}

static ssize_t battery_calibration_store(struct device *dev,
					 struct device_attribute *attr,
					 const char *buf, size_t count)
{
	struct kestrel *k = dev_get_drvdata(dev);
	bool on;
	int ret;

	ret = kstrtobool(buf, &on);
	if (ret)
		return ret;

	guard(mutex)(&k->lock);
	ret = batt_set(k, KESTREL_BATT_CALIBRATION, on);
	return ret ? ret : count;
}
static DEVICE_ATTR_RW(battery_calibration);

static int usb_read(struct kestrel *k, u8 *limit)
{
	u32 arg = KESTREL_USB_GET_ARG;
	u8 out[8];
	size_t len = sizeof(out);
	int ret;

	ret = kestrel_wmi_call(k, KESTREL_GUID_APGE, KESTREL_M_APGE_GET,
			       &arg, sizeof(arg), out, &len);
	if (ret)
		return ret;
	return kestrel_usb_parse(out, len, limit);
}

static ssize_t usb_charging_show(struct device *dev,
				 struct device_attribute *attr, char *buf)
{
	struct kestrel *k = dev_get_drvdata(dev);
	u8 limit;
	int ret;

	guard(mutex)(&k->lock);
	ret = usb_read(k, &limit);
	if (ret)
		return ret;
	return limit ? sysfs_emit(buf, "%u\n", limit) : sysfs_emit(buf, "off\n");
}

static ssize_t usb_charging_store(struct device *dev,
				  struct device_attribute *attr,
				  const char *buf, size_t count)
{
	struct kestrel *k = dev_get_drvdata(dev);
	unsigned int limit;
	u64 arg;
	int ret;

	if (kstrtouint(buf, 10, &limit) || !kestrel_usb_limit_valid(limit))
		return -EINVAL;

	arg = kestrel_usb_set_arg(limit);
	guard(mutex)(&k->lock);
	ret = kestrel_wmi_set(k, KESTREL_GUID_APGE, KESTREL_M_APGE_SET,
			      &arg, sizeof(arg));
	return ret ? ret : count;
}

static DEVICE_ATTR_RW(usb_charging);

static struct attribute *battery_attrs[] = {
	&dev_attr_battery_calibration.attr,
	&dev_attr_usb_charging.attr,
	NULL
};

static umode_t battery_visible(struct kobject *kobj, struct attribute *attr, int n)
{
	struct kestrel *k = dev_get_drvdata(kobj_to_dev(kobj));

	if (attr == &dev_attr_battery_calibration.attr)
		return k->caps & KESTREL_CAP_CALIBRATION ? attr->mode : 0;
	if (attr == &dev_attr_usb_charging.attr)
		return k->caps & KESTREL_CAP_USB_CHARGE ? attr->mode : 0;
	return 0;
}

const struct attribute_group kestrel_battery_group = {
	.attrs = battery_attrs,
	.is_visible = battery_visible,
};

int kestrel_battery_probe(struct kestrel *k)
{
	struct kestrel_batt_status st;
	u8 usb_limit;

	if (!usb_read(k, &usb_limit))
		k->caps |= KESTREL_CAP_USB_CHARGE;

	if (batt_read(k, &st))
		return 0;
	if (st.functions & KESTREL_BATT_CALIBRATION)
		k->caps |= KESTREL_CAP_CALIBRATION;
#ifdef KESTREL_HAS_POWER_SUPPLY_EXT
	if (!(st.functions & KESTREL_BATT_LIMIT))
		return 0;

	k->caps |= KESTREL_CAP_CHARGE_LIMIT;
	k->batt_hook.name = "kestrel-wmi";
	k->batt_hook.add_battery = batt_add;
	k->batt_hook.remove_battery = batt_remove;
	return devm_battery_hook_register(k->dev, &k->batt_hook);
#else
	return 0;
#endif
}

void kestrel_battery_resume(struct kestrel *k)
{
	if (k->charge_touched && batt_set(k, KESTREL_BATT_LIMIT, k->charge_limit))
		dev_warn(k->dev, "could not restore the charge limit after resume\n");
}
