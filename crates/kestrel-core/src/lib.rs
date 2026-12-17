// SPDX-License-Identifier: GPL-3.0-or-later
//! Kestrel's settings model: keys and values, how they map to sysfs, profile
//! application, the configuration file and the mode-key rule.

pub mod hwmap;
pub mod keys;
pub mod value;

pub use keys::{KEYS, KeyDef, Kind, Scope, validate, validate_settings};
pub use value::{Mode, Rgb, Settings, Value};
