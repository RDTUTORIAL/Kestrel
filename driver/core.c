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

/* Legacy machines require opt-in for the exact product code. */
static char *legacy_rgb;
module_param(legacy_rgb, charp, 0444);
MODULE_PARM_DESC(legacy_rgb, "Approved legacy keyboard model code");
static bool keyboard_only;

#define KESTREL_MODEL(vendor, product, evidence) { \
	.ident = product, \
	.driver_data = (void *)#evidence, \
	.matches = { \
		DMI_EXACT_MATCH(DMI_SYS_VENDOR, vendor), \
		DMI_EXACT_MATCH(DMI_PRODUCT_NAME, product), \
	}, \
},
static const struct dmi_system_id kestrel_dmi_table[] = {
#include "models.h"
	{ }
};
#undef KESTREL_MODEL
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

	ret = keyboard_only ? 0 : kestrel_logo_probe(k);
	if (ret)
		return ret;

	ret = kestrel_kbd_probe(k, keyboard_only);
	if (ret)
		return ret;

	ret = keyboard_only ? 0 : kestrel_battery_probe(k);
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
	const struct dmi_system_id *model = dmi_first_match(kestrel_dmi_table);
	const char *evidence;

	if (!model || !wmi_has_guid(KESTREL_GUID_GAMING))
		return -ENODEV;
	evidence = model->driver_data;
	keyboard_only = strcmp(evidence, "FULL") != 0;
	if (keyboard_only) {
		const char *code = strrchr(model->ident, ' ');

		if (!code || !legacy_rgb || strcmp(legacy_rgb, code + 1) ||
		    (strcmp(evidence, "RGB") && strcmp(evidence, "BOTH")))
			return -ENODEV;
	} else if (!wmi_has_guid(KESTREL_GUID_APGE) ||
		   !wmi_has_guid(KESTREL_GUID_BATT)) {
		return -ENODEV;
	}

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
MODULE_VERSION("0.2.0");
MODULE_LICENSE("GPL");
