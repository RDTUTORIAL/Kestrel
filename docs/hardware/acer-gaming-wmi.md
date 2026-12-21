# Acer gaming WMI interface: verified notes

Facts in this file were either decoded from the laptop's own BIOS or measured on
real hardware. Each entry says which. Reference machine: Acer Predator Helios Neo 16
**PHN16-72**, BIOS V1.10 (2024-03-20), Linux 7.2.4.

## Sources

- **BIOS MOF:** the binary MOF at `/sys/bus/wmi/devices/05901221-D566-11D1-B2F0-00A0C9062910-*/bmof`,
  decompressed (DS01) and parsed. This gives class names, GUIDs and method IDs.
- **Live:** a test kernel module that calls one WMI method and prints the raw ACPI result.
  Fan results were checked against hwmon RPM.
- **Vendor app (static analysis):** used only to learn the bit layouts. No vendor code or data is
  redistributed.

## Classes and GUIDs (BIOS MOF)

| Class | GUID | Use |
|---|---|---|
| AcerGamingFunction | `7A4DDFE7-5B5D-40B4-8595-4408E0CC7F56` | fans, modes, lighting |
| APGeAction | `61EF69EA-865C-4BC3-A502-A0DEBA0CB531` | `SetFunction` = 1, `GetFunction` = 2 |
| APGeEvent | `676AA15E-6A47-4D9F-A2CC-1E6D18D14026` | hotkey / mode-key / AC / battery-boost events |
| BatteryControl | `79772EC5-04B1-4BFD-843C-61E7F77B6CC9` | battery health / charge limit |

## AcerGamingFunction method IDs (BIOS MOF)

| ID | Method | ID | Method |
|---|---|---|---|
| 1 | SetGamingProfile | 14 | SetGamingFanBehavior |
| 2 | SetGamingLED | 15 | GetGamingFanBehavior |
| 3 | GetGamingProfile | 16 | SetGamingFanSpeed |
| 4 | GetGamingLED | 17 | GetGamingFanSpeed |
| 5 | GetGamingSysInfo | 18 | SetGamingFanTable |
| 6 | SetGamingRgbKb | 19 | GetGamingFanTable |
| 7 | GetGamingRgbKb | 20 | SetGamingKBBacklight (byte array) |
| 8 | SetGamingProfileSetting | 21 | GetGamingKBBacklight |
| 9 | GetGamingProfileSetting | 22 | SetGamingMiscSetting |
| 10 | SetGamingLEDBehavior | 23 | GetGamingMiscSetting |
| 11 | GetGamingLEDBehavior | 24 | SetCPUOverclockingProfile |
| 12 | SetGamingLEDColor | 25 | GetCPUOverclockingProfile |
| 13 | GetGamingLEDColor | | |

All inputs are a u64 unless marked. Outputs come back as an 8-byte buffer (Get) or a 4-byte buffer (Set),
where byte 0 is the status (0 = success).

## Verified on PHN16-72 (live)

**Capabilities**
- **`GetGamingSysInfo(0)`** returns `00 00 00 27 02 00 00 00`. The fan bitmap is `(out >> 24) & 0xFFFF = 0x0227`:
  bit 1 is the CPU fan and bit 5 is GPU fan 1.
- **`GetGamingMiscSetting(0x0A)`** returns byte 1 = `0x73`, the supported modes {0, 1, 4, 5, 6}.

**Modes**
- **Set:** `SetGamingMiscSetting((mode << 8) | 0x0B)`.
- **Read:** `GetGamingMiscSetting(0x0B)`, mode in byte 1.
- **Values:** Quiet 0, Balanced 1, Performance 4, Turbo 5, Eco 6. Upstream `acer_wmi` exposes them as
  `platform_profile` (`quiet`, `balanced`, `balanced-performance`, `performance`, `low-power`) and
  stays in sync when the mode is set through WMI.

**Mode key**
- Upstream `acer_wmi` (Linux 7.2) cycles the profile on each press:
  balanced → balanced-performance → performance → low-power → quiet → balanced.
- The vendor app skips Eco (`low-power`) on AC. Upstream does not.

**Fans**
- **`SetGamingFanBehavior`** takes `(values << 16) | mask`. Mask bits: 0 = CPU, 3 = GPU1. Each fan has a
  2-bit value at shift `2 × mask_bit`: 1 = auto, 2 = max, 3 = custom.
  - Auto `0x410009`: measured 3000/2608 RPM (CPU/GPU).
  - Max `0x820009`: measured 7500/7142 RPM.
- **`SetGamingFanSpeed`** takes `(percent << 8) | fan_id`, with CPU = 1 and GPU1 = 4. Custom 30% measured
  about 4400/4000 RPM, still falling when sampled.
- Upstream `acer_wmi` hwmon `pwm1`/`pwm2` with `pwmN_enable` (1 = manual, 2 = auto) also works:
  `pwm1 = 200` gave 6000 RPM. Reading `pwmN_enable` returns `-ENXIO` until it has been written once.

**Lid logo (LED group 0x01)**
- **Present:** `GetGamingLEDBehavior(1)` byte 0 == 0.
- **Colour:** `SetGamingLEDColor(0x01 | R<<8 | G<<16 | B<<24 | brightness<<32 | speed<<40)`.
  - Brightness is 0–100.
  - Read back with `GetGamingLEDColor(1)`, laid out as bytes `[status, R, G, B, brightness, …]`.
  - Found stored as R = G = B = 0, which is why the logo looked off on Linux.
- **Effect:** `SetGamingLEDBehavior(0x01 | effect<<16)`, where 1 = static. Read back with
  `GetGamingLEDBehavior(1)`, effect in byte 1.
- Verified: setting red, static made the logo light red.

**Keyboard**
- `GetGamingKBBacklight(1)` returns `00 00 00 64 ff …`.

**Keyboard idle timeout (APGeAction)**
- **Hotkey number:** from SMBIOS type 170. Skip the 14-byte header, then read 4-byte entries
  `{u8 key, u8 ?, u16 device_bitmap}` and take the entry with bitmap `0x0008` and key in
  0x81..0x9F. On the PHN16-72 that key is `0x84`.
- **Read:** `GetFunction` (method 2, u32 input) with `0x00080001 | hk<<8`. The output is
  `[status, ec, mask lo, mask hi, brightness, timeout, ...]`.
- **Set:** `SetFunction` (method 1, u64) with `0x02 | hk<<8 | 0x08<<16 | brightness<<32 | timeout<<40`.
  Use timeout `0x1E` for 30 s or `0` for off.
- **Verified:** setting timeout 0 with brightness 100 read back as mask `0x0008`, brightness `0x64`,
  timeout 0. Before that write, the read returned all zeros. The owner confirmed the backlight
  then stays on after more than 30 s idle.

**Keyboard lighting**
- **`SetGamingLED` (method 2)** takes a 16-byte buffer: byte 0 = `0x08` (keyboard), byte 5 = mask of
  lit zones. Accepted with status 0.
- **`SetGamingKBBacklight` (method 20)** takes 16 bytes: `[mode, speed, brightness, 0, direction, R, G, B, 3, device, 0…]`.
  - Modes: 0 static, 1 breathing, 2 neon, 3 wave, 4 shifting, 5 zoom, 6 meteor, 7 twinkling.
  - Speed 1–9, brightness 0–100. Direction 1 right, 2 left, 3 up, 4 down (wave only). Device 1 = keyboard.
  - After a lighting write, `GetGamingKBBacklight(1)` returns `[status, mode, speed, brightness, ?, direction, R, G, B, 3 at offset 9, …]`.
    The effect colour is at offsets 6-8, verified: after writing breathing with `255 128 0` it read
    `00 01 05 64 ff 01 ff 80 00 03 00 00 00 00 00 00`. All zero means no colour set.
  - On PHN16-72 BIOS V1.10, the static state after boot also returned
    `00 00 00 64 ff 00 00 00 00 00 00 00 00 00 00 00`. After applying a static
    profile, byte 9 changed to `03`. Accept the initial pattern only on this
    model, with brightness in the range 0–100. Other models still require `03`.
- **`SetGamingRgbKb` (method 6)** takes `zone_bit | R<<8 | G<<16 | B<<24`, with zone bits 1, 2, 4, 8.
  Send it once per zone.
- **Static sequence:** SetGamingLED zone mask, then KBBacklight in mode 0, then RgbKb for each zone.
  Every step returned status 0. Verified by eye: zones 1–4 lit red, green, blue, white, left to right.

**Battery (BatteryControl)**
- Method IDs, from the BIOS MOF in declaration order: 19 GetBattInfoInterface,
  20 GetBatteryHealthControlStatus, 21 SetBatteryHealthControl, 22 GetBatteryFunctionData,
  23 SetBatteryFunctionData.
- **Read (method 20):** input `01 01 00 00`. Output is `[function_list, ret, ret, status0, status1, ...]`.
  The PHN16-72 returns function_list `0x03`, meaning both the 80 % health limit and calibration are supported.
- **Set (method 21):** input is 8 bytes, `[battery=1, mask, on, 0, 0, 0, 0, 0]`. Mask 1 is the
  80 % limit and mask 2 is calibration. Verified: the limit turned on and back off, and status0
  read back 1 then 0.
- **Calibration (method 21, mask 2):** on made status1 (byte 4) read 1, off made it 0. Verified with
  AC connected, and stopped immediately.
- **Method 22 (adaptive charging):** returns code 1, so not supported here.

**Power-off USB charging (APGeAction function 4)**
- `GetFunction(4)` returns `00 0f 1e`, which reads as state `0x0F` and limit 30 %. Write path verified with the debug module (`a4 2 4` = read, `a 1 <value>` = set; value is limit<<16 | 0x0f04):
  - read: `00 0f 1e` (limit 30)
  - set `0x140f04` (limit 20): returns 0, read-back `00 0f 14`
  - set `0x0f04` (off, limit 0): `AE_NOT_FOUND` (ACPI error in `\_SB.PC00.WMID.WMAA`), read-back unchanged `00 0f 14`
  - set `0x1e0f04` (limit 30): returns 0, read-back `00 0f 1e`
  - set `0x0a0f04` (limit 10): returns 0, read-back `00 0f 0a`
  - set `0x1e0004` (state byte 0): `AE_NOT_FOUND` as well
  - Result: the floor is settable to 10/20/30; turning the feature off is not supported by this firmware.

**Driver-verified writes (feat/kestrel-wmi-driver)**
- Logo writes for breathing (3), neon and static effects, and speed were accepted with status 0.
  The visual check of breathing and neon is pending.
- Single-zone `SetGamingRgbKb` writes after the full sequence were accepted (status 0). The visual
  check is pending.
- Unloading the module with `LED_RETAIN_AT_SHUTDOWN` leaves `GetGamingKBBacklight` and
  `GetGamingLEDColor` unchanged (5 cycles).

**Not yet verified**
- The 30 s keyboard timeout, by eye.
- That the firmware default timeout is 30 s.
- Whether calibration reads 0 when it ends by itself.
- Logo effect values 3 and 4, by eye.
