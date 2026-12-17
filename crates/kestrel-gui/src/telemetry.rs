// SPDX-License-Identifier: GPL-3.0-or-later
//! Sensors the app reads itself: temperatures, CPU load and the battery.
//! Nothing here needs privileges, and nothing wakes the discrete GPU.

use std::collections::VecDeque;

use kestrel_hw::Hw;

/// Samples kept per series: one minute at one sample a second.
pub const HISTORY: usize = 60;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Battery {
    pub percent: i64,
    /// `Charging`, `Discharging`, `Full` or `Not charging`, as the kernel reports it.
    pub status: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reading {
    /// Degrees Celsius.
    pub cpu_temp: Option<f32>,
    pub gpu_temp: Option<f32>,
    /// Percent busy since the previous reading.
    pub cpu_load: Option<f32>,
    pub battery: Option<Battery>,
    pub calibration: Option<bool>,
}

/// The last `HISTORY` values of one series.
#[derive(Clone, Debug, Default)]
pub struct History(VecDeque<f32>);

impl History {
    pub fn push(&mut self, v: Option<f32>) {
        if let Some(v) = v {
            if self.0.len() == HISTORY {
                self.0.pop_front();
            }
            self.0.push_back(v);
        }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// SVG path commands for a sparkline in a 100×100 box: newest sample at the
    /// right edge, `lo` at the bottom and `hi` at the top. Empty with fewer
    /// than two samples.
    pub fn sparkline(&self, lo: f32, hi: f32) -> String {
        if self.0.len() < 2 {
            return String::new();
        }
        let step = 100.0 / (HISTORY - 1) as f32;
        let start = (HISTORY - self.0.len()) as f32 * step;
        let span = (hi - lo).max(f32::EPSILON);
        self.0
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let x = start + i as f32 * step;
                let y = 100.0 - ((v - lo) / span).clamp(0.0, 1.0) * 100.0;
                format!("{} {x:.1} {y:.1}", if i == 0 { "M" } else { "L" })
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
}

pub struct Telemetry {
    hw: Hw,
    /// (busy, total) jiffies at the previous reading.
    prev_cpu: Option<(u64, u64)>,
    pub cpu_temp: History,
    pub gpu_temp: History,
    pub cpu_load: History,
}

impl Telemetry {
    pub fn new(hw: Hw) -> Self {
        Self {
            hw,
            prev_cpu: None,
            cpu_temp: History::default(),
            gpu_temp: History::default(),
            cpu_load: History::default(),
        }
    }

    /// Reads every sensor once and appends to the histories.
    pub fn sample(&mut self) -> Reading {
        let r = Reading {
            cpu_temp: self.cpu_temp_now(),
            gpu_temp: self.acer_temp(2),
            cpu_load: self.cpu_load_now(),
            battery: self.battery_now(),
            calibration: match self
                .hw
                .read(&format!("{}/battery_calibration", kestrel_hw::KESTREL_DEV))
                .as_deref()
            {
                Ok("1") => Some(true),
                Ok("0") => Some(false),
                _ => None,
            },
        };
        self.cpu_temp.push(r.cpu_temp);
        self.gpu_temp.push(r.gpu_temp);
        self.cpu_load.push(r.cpu_load);
        r
    }

    fn millidegrees(&self, file: &str) -> Option<f32> {
        self.hw.read(file).ok()?.parse::<f32>().ok().map(|m| m / 1000.0)
    }

    /// `acer` hwmon: temp1 is the CPU and temp2 the GPU, read by the embedded controller.
    fn acer_temp(&self, n: u8) -> Option<f32> {
        let dir = self.hw.hwmon("acer")?;
        self.millidegrees(&format!("{dir}/temp{n}_input"))
    }

    fn cpu_temp_now(&self) -> Option<f32> {
        self.acer_temp(1).or_else(|| {
            let dir = self.hw.hwmon("coretemp")?;
            let label = self
                .hw
                .list(&dir)
                .into_iter()
                .filter(|f| f.ends_with("_label"))
                .find(|f| self.hw.read(&format!("{dir}/{f}")).is_ok_and(|l| l == "Package id 0"))?;
            self.millidegrees(&format!("{dir}/{}", label.replace("_label", "_input")))
        })
    }

    fn cpu_load_now(&mut self) -> Option<f32> {
        let stat = self.hw.read("proc/stat").ok()?;
        let (busy, total) = parse_cpu_line(stat.lines().next()?)?;
        let prev = self.prev_cpu.replace((busy, total));
        let (pb, pt) = prev?;
        let dt = total.checked_sub(pt).filter(|d| *d > 0)?;
        Some(busy.saturating_sub(pb) as f32 * 100.0 / dt as f32)
    }

    fn battery_now(&self) -> Option<Battery> {
        let dir = self.hw.battery()?;
        Some(Battery {
            percent: self.hw.read(&format!("{dir}/capacity")).ok()?.parse().ok()?,
            status: self.hw.read(&format!("{dir}/status")).unwrap_or_default(),
        })
    }
}

/// Busy and total jiffies from the aggregate `cpu` line of `/proc/stat`.
/// Idle is `idle + iowait` (fields 4 and 5).
pub fn parse_cpu_line(line: &str) -> Option<(u64, u64)> {
    let mut it = line.split_whitespace();
    if it.next()? != "cpu" {
        return None;
    }
    let v: Vec<u64> = it.map_while(|f| f.parse().ok()).collect();
    if v.len() < 4 {
        return None;
    }
    let total: u64 = v.iter().sum();
    let idle = v[3] + v.get(4).copied().unwrap_or(0);
    Some((total - idle, total))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kestrel_hw::fake::FakeSysfs;

    fn fake() -> FakeSysfs {
        let f = FakeSysfs::new();
        for (p, v) in [
            ("sys/class/hwmon/hwmon4/temp1_input", "68000"),
            ("sys/class/hwmon/hwmon4/temp2_input", "45500"),
            ("proc/stat", "cpu  100 0 100 700 100 0 0 0 0 0\ncpu0 1 2 3 4\n"),
        ] {
            let path = f.root().join(p);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, v).unwrap();
        }
        f
    }

    #[test]
    fn calibration_requires_a_valid_driver_reading() {
        let f = fake();
        let mut t = Telemetry::new(f.hw());
        let flag = "sys/devices/platform/kestrel-wmi/battery_calibration";
        for (raw, expected) in [("0", Some(false)), ("1", Some(true)), ("invalid", None)] {
            f.set(flag, raw);
            assert_eq!(t.sample().calibration, expected);
        }
        std::fs::remove_file(f.root().join(flag)).unwrap();
        assert_eq!(t.sample().calibration, None);
    }

    #[test]
    fn reads_temperatures_battery_and_load() {
        let f = fake();
        let mut t = Telemetry::new(f.hw());
        let r = t.sample();
        assert_eq!(r.cpu_temp, Some(68.0));
        assert_eq!(r.gpu_temp, Some(45.5));
        assert_eq!(r.cpu_load, None, "load needs two readings");
        assert_eq!(r.battery, Some(Battery { percent: 100, status: "Full".into() }));
        f.set("proc/stat", "cpu  200 0 200 800 100 0 0 0 0 0");
        // busy +200, total +300
        let load = t.sample().cpu_load.unwrap();
        assert!((load - 66.666).abs() < 0.01, "{load}");
        assert_eq!(t.cpu_temp.len(), 2);
    }

    #[test]
    fn falls_back_to_coretemp_and_reports_missing_gpu() {
        let f = fake();
        std::fs::remove_file(f.root().join("sys/class/hwmon/hwmon4/temp1_input")).unwrap();
        std::fs::remove_file(f.root().join("sys/class/hwmon/hwmon4/temp2_input")).unwrap();
        for (p, v) in [
            ("sys/class/hwmon/hwmon7/name", "coretemp"),
            ("sys/class/hwmon/hwmon7/temp2_label", "Core 0"),
            ("sys/class/hwmon/hwmon7/temp2_input", "50000"),
            ("sys/class/hwmon/hwmon7/temp1_label", "Package id 0"),
            ("sys/class/hwmon/hwmon7/temp1_input", "71000"),
        ] {
            let path = f.root().join(p);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, v).unwrap();
        }
        let r = Telemetry::new(f.hw()).sample();
        assert_eq!(r.cpu_temp, Some(71.0));
        assert_eq!(r.gpu_temp, None);
    }

    #[test]
    fn cpu_line_parsing() {
        assert_eq!(parse_cpu_line("cpu  1 2 3 4 5 6 7"), Some((19, 28)));
        assert_eq!(parse_cpu_line("cpu0 1 2 3 4"), None);
        assert_eq!(parse_cpu_line("cpu 1 2"), None);
    }

    #[test]
    fn history_is_bounded_and_draws() {
        let mut h = History::default();
        assert_eq!(h.sparkline(0.0, 100.0), "");
        for i in 0..70 {
            h.push(Some(i as f32));
        }
        h.push(None);
        assert_eq!(h.len(), HISTORY);
        let p = h.sparkline(0.0, 100.0);
        assert!(p.starts_with("M 0.0 90.0 L 1.7 89.0"), "{p}");
        assert!(p.ends_with("L 100.0 31.0"), "{p}");
        let mut two = History::default();
        two.push(Some(50.0));
        two.push(Some(150.0));
        assert_eq!(two.sparkline(0.0, 100.0), "M 98.3 50.0 L 100.0 0.0");
    }
}
