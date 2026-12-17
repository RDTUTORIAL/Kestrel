// SPDX-License-Identifier: GPL-3.0-or-later
mod bridge;
mod snapshot;
mod telemetry;
slint::include_modules!();
mod ui;
pub use ui::attach;
