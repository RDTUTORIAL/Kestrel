// SPDX-License-Identifier: GPL-2.0
/*
 * The only file that talks to firmware. If the legacy GUID-based WMI API
 * is removed from the kernel, only this file has to change.
 */
#include <linux/acpi.h>
#include <linux/minmax.h>
#include <linux/slab.h>
#include <linux/string.h>

#include "kestrel.h"

int kestrel_wmi_call(struct kestrel *k, const char *guid, u32 method,
		     const void *in, size_t in_len, u8 *out, size_t *out_len)
{
	struct acpi_buffer input = { in_len, (void *)in };
	struct acpi_buffer output = { ACPI_ALLOCATE_BUFFER, NULL };
	union acpi_object *obj;
	acpi_status status;
	size_t n = 0;
	int ret = 0;

	status = wmi_evaluate_method(guid, 0, method, &input, &output);
	if (ACPI_FAILURE(status)) {
		dev_warn_ratelimited(k->dev, "WMI %.8s method %u failed: %s\n",
				     guid, method, acpi_format_exception(status));
		return -EIO;
	}

	obj = output.pointer;
	if (!obj) {
		ret = -ENODATA;
	} else if (obj->type == ACPI_TYPE_BUFFER) {
		n = min_t(size_t, obj->buffer.length, *out_len);
		memcpy(out, obj->buffer.pointer, n);
	} else if (obj->type == ACPI_TYPE_INTEGER) {
		u64 v = obj->integer.value;

		n = min_t(size_t, sizeof(v), *out_len);
		memcpy(out, &v, n);
	} else {
		ret = -EPROTO;
	}
	kfree(obj);

	if (ret)
		dev_warn_ratelimited(k->dev, "WMI %.8s method %u: unexpected output (%d)\n",
				     guid, method, ret);
	*out_len = n;
	return ret;
}

int kestrel_wmi_set(struct kestrel *k, const char *guid, u32 method,
		    const void *in, size_t in_len)
{
	u8 out[8];
	size_t len = sizeof(out);
	int ret;

	ret = kestrel_wmi_call(k, guid, method, in, in_len, out, &len);
	if (ret)
		return ret;
	if (!len || out[0]) {
		dev_warn_ratelimited(k->dev, "WMI %.8s method %u returned status 0x%02x\n",
				     guid, method, len ? out[0] : 0xff);
		return -EIO;
	}
	return 0;
}
