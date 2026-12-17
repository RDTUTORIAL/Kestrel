# Kestrel

**Kestrel is a Linux alternative to Acer PredatorSense, written in Rust.**
On supported Acer Predator and Nitro laptops, you can adjust performance and fan speeds,
customise keyboard and logo lighting, and set a battery charge limit.
Save your settings as profiles for gaming, work or battery use.

![Kestrel showing CPU and GPU temperatures, performance modes and fan controls with sample readings](docs/images/performance.png)

## Tested on

**Acer Predator Helios Neo 16 (PHN16-72) running Arch Linux** is the only laptop
tested directly with Kestrel. Debian, Ubuntu and Fedora have been checked in
containers and build tests.

Some older Acer laptops have experimental support for keyboard lighting or
power modes. [Check your model](docs/compatibility.md#legacy-acer-models).

## Installation

[Download the latest release](https://github.com/RDTUTORIAL/Kestrel/releases/latest)
and follow the instructions on the release page, or install from Git as your regular user.

```sh
git clone https://github.com/RDTUTORIAL/Kestrel.git
cd Kestrel
./install.sh --lang en
```

The installer checks your laptop and asks before making changes. If anything
is missing, follow the [setup guide](docs/compatibility.md#setup) and run the installer again.
On fully supported laptops, Kestrel replaces the desktop’s power profile service.

When setup finishes, open **Kestrel** from your application menu.
The app is available in English and Indonesian.

[User guide](docs/usage.md) · [Compatibility and removal](docs/compatibility.md) · [Developer guide](docs/development.md)

Kestrel is an independent project and is not affiliated with Acer.
