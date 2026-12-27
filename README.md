# Kestrel – Open-source PredatorSense alternative for Linux

Kestrel lets you control fans, switch performance modes, customise keyboard RGB
and limit battery charging on supported Acer gaming laptops. The desktop app
uses Rust and Slint. You can also manage settings from the terminal with
`kestrelctl`.

[Download the latest source release](https://github.com/RDTUTORIAL/Kestrel/releases/latest) · [Check your model](docs/compatibility.md) · [Bahasa Indonesia](docs/README.id.md)

![Kestrel showing CPU and GPU temperatures, performance modes and fan controls with sample readings](docs/images/performance.png)

## Supported Acer laptops

**Acer Predator Helios Neo 16 (PHN16-72) on Arch Linux** is the only combination
tested directly on hardware. The controls shown here describe that model.

Some older Predator and Nitro models have experimental support for keyboard
lighting or a limited set of power modes. Check the [model list](docs/compatibility.md#legacy-acer-models)
before installing. A similar model name does not guarantee the same controls.

## Installation

Follow the instructions on the [release page](https://github.com/RDTUTORIAL/Kestrel/releases/latest)
or clone the repository. Run the hardware check as your regular user.

```sh
git clone https://github.com/RDTUTORIAL/Kestrel.git
cd Kestrel
./install.sh --check
```

The check makes no system changes. Resolve any blockers using the
[setup guide](docs/compatibility.md#setup). When the check passes, run
`./install.sh --lang en` and review the installation plan before confirming.
Full installation replaces the desktop power profile service. Limited
installation leaves it in place.

Open **Kestrel** from the application menu as your regular user.
Switch between English and Indonesian in the top bar.

## Frequently asked questions

### Can I use Acer PredatorSense on Linux?

Kestrel is an independent Linux alternative. It runs natively and does not
require the Windows PredatorSense application. To decide whether it fits
your laptop, run `./install.sh --list` and compare the model code with yours.

### How do I control Acer Predator fans on Linux?

Open **Performance** and choose **Auto**, **Manual** or **Max** for each fan.
Manual reveals a speed slider. Changes take effect immediately. Quiet and Eco
return both fans to automatic control. [See how profiles work](docs/usage.md#profiles).

### How do I change keyboard RGB lighting?

Open **Keyboard**, choose **Static**, select a zone and pick a colour.
Click **Apply** to send it to the keyboard. The lid logo has a separate
Apply button. [Explore effects and presets](docs/usage.md#lighting).

### Can I save a different battery charge limit for each profile?

No. The charge limit is global. Profiles store performance mode, fan settings
and lighting. [See battery and profile controls](docs/usage.md#applying-changes).

### Can I use Kestrel as a NitroSense alternative?

Only for specific features. For example, the Acer Nitro AN515-57 is listed for
experimental RGB control only. Do not assume fan control or battery support
from an RGB listing. [Read about limited installation](docs/compatibility.md#limited-installation).

### How do I install Kestrel on Arch Linux?

Install the [build requirements](docs/compatibility.md#setup), including headers
for your kernel (`linux-headers` for `linux`, `linux-lts-headers` for `linux-lts`).
Then follow the [installation steps](#installation) above.

### Does Kestrel work on Ubuntu, Fedora or Debian?

Ubuntu 24.04, Fedora 45 and Debian 13 have container and driver build checks
only. Desktop and hardware behaviour on those distributions remains unverified.
See [kernel requirements and known limitations](docs/compatibility.md#linux-distributions).

[User guide](docs/usage.md) · [Removal and recovery](docs/compatibility.md#deployment-and-recovery) · [Developer guide](docs/development.md)

Kestrel is an independent project and is not affiliated with Acer.
