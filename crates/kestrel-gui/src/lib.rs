// SPDX-License-Identifier: GPL-3.0-or-later
mod bridge;
mod performance;
mod snapshot;
mod telemetry;
slint::include_modules!();
mod ui;
pub use ui::attach;
