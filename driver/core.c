// SPDX-License-Identifier: GPL-2.0
/*
 * kestrel_wmi: keyboard RGB, lid logo, keyboard timeout and battery
 * controls for Acer gaming laptops. Runs alongside acer_wmi, which keeps
 * fans and platform profiles.
 */
#include <linux/acpi.h>
#include <linux/dmi.h>
#include <linux/module.h>
#include <linux/platform_device.h>
#include <linux/sysfs.h>

#include "kestrel.h"

static bool force;
module_param(force, bool, 0444);
MODULE_PARM_DESC(force, "Bind on machines not in the DMI allowlist (testing only)");

static const struct dmi_system_id kestrel_dmi_table[] = {
	{
		.ident = "Acer Predator PHN16-72",
		.matches = {
			DMI_MATCH(DMI_SYS_VENDOR, "Acer"),
			DMI_MATCH(DMI_PRODUCT_NAME, "Predator PHN16-72"),
		},
	},
	{ }
};
MODULE_DEVICE_TABLE(dmi, kestrel_dmi_table);

ssize_t kestrel_show_choice(char *buf, const char * const *names, size_t n,
			    size_t active)
{
	ssize_t len = 0;
	size_t i;

	for (i = 0; i < n; i++)
		len += sysfs_emit_at(buf, len, i == active ? "[%s] " : "%s ",
				     names[i]);
	if (len)
		buf[len - 1] = '\n';
	return len;
}

static void kestrel_log_caps(struct kestrel *k)
{
	static const char * const names[KESTREL_CAP_COUNT] = {
		"lid logo", "keyboard RGB", "keyboard timeout",
		"charge limit", "battery calibration", "power-off USB charging",
	};
	unsigned int i;

	for (i = 0; i < KESTREL_CAP_COUNT; i++)
		dev_info(k->dev, "%s: %s\n", names[i],
			 k->caps & BIT(i) ? "found" : "not found");
}

static int kestrel_probe(struct platform_device *pdev)
{
	struct kestrel *k;
	int ret;

	k = devm_kzalloc(&pdev->dev, sizeof(*k), GFP_KERNEL);
	if (!k)
		return -ENOMEM;
	k->dev = &pdev->dev;
	ret = devm_mutex_init(&pdev->dev, &k->lock);
	if (ret)
		return ret;
	platform_set_drvdata(pdev, k);

	ret = kestrel_logo_probe(k);
	if (ret)
		return ret;

	ret = kestrel_kbd_probe(k);
	if (ret)
		return ret;

	ret = kestrel_battery_probe(k);
	if (ret)
		return ret;

	kestrel_log_caps(k);
	if (!k->caps)
		return -ENODEV;
	return 0;
}

static int kestrel_resume(struct device *dev)
{
	struct kestrel *k = dev_get_drvdata(dev);

	guard(mutex)(&k->lock);
	kestrel_kbd_resume(k);
	kestrel_logo_resume(k);
	kestrel_battery_resume(k);
	return 0;
}

static DEFINE_SIMPLE_DEV_PM_OPS(kestrel_pm, NULL, kestrel_resume);

static const struct attribute_group *kestrel_groups[] = {
	&kestrel_kbd_group,
	&kestrel_logo_group,
	&kestrel_battery_group,
	NULL
};

static struct platform_driver kestrel_driver = {
	.driver = {
		.name = "kestrel-wmi",
		.dev_groups = kestrel_groups,
		.pm = pm_sleep_ptr(&kestrel_pm),
	},
};

static struct platform_device *kestrel_pdev;

static int __init kestrel_init(void)
{
	if (!wmi_has_guid(KESTREL_GUID_GAMING) ||
	    !wmi_has_guid(KESTREL_GUID_APGE) ||
	    !wmi_has_guid(KESTREL_GUID_BATT))
		return -ENODEV;
	if (!force && !dmi_check_system(kestrel_dmi_table))
		return -ENODEV;

	kestrel_pdev = platform_create_bundle(&kestrel_driver, kestrel_probe,
					      NULL, 0, NULL, 0);
	return PTR_ERR_OR_ZERO(kestrel_pdev);
}

static void __exit kestrel_exit(void)
{
	platform_device_unregister(kestrel_pdev);
	platform_driver_unregister(&kestrel_driver);
}

module_init(kestrel_init);
module_exit(kestrel_exit);

MODULE_DESCRIPTION("Acer gaming laptop lighting and battery controls");
MODULE_LICENSE("GPL");
