// SPDX-License-Identifier: GPL-3.0-or-later
//! The mode-key rule: skip Eco while on AC, as the vendor app does.

use crate::value::Mode;

/// Upstream acer_wmi cycles balanced → performance → turbo → eco → quiet on
/// each key press. When the cycle lands on Eco while on AC, continue to Quiet.
///
/// Returns the mode to switch to, or `None` to accept the change.
pub fn eco_skip(prev: Option<Mode>, new: Mode, on_ac: bool, enabled: bool, own_write: bool) -> Option<Mode> {
    let from_key = prev == Some(Mode::Turbo) && !own_write;
    (enabled && on_ac && new == Mode::Eco && from_key).then_some(Mode::Quiet)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_only_the_key_cycle_on_ac() {
        let t = Some(Mode::Turbo);
        assert_eq!(eco_skip(t, Mode::Eco, true, true, false), Some(Mode::Quiet));
        // battery, disabled, or our own write: keep Eco
        assert_eq!(eco_skip(t, Mode::Eco, false, true, false), None);
        assert_eq!(eco_skip(t, Mode::Eco, true, false, false), None);
        assert_eq!(eco_skip(t, Mode::Eco, true, true, true), None);
        // Eco chosen from anything other than Turbo is a deliberate choice
        assert_eq!(eco_skip(Some(Mode::Balanced), Mode::Eco, true, true, false), None);
        assert_eq!(eco_skip(None, Mode::Eco, true, true, false), None);
        // other modes are never touched
        assert_eq!(eco_skip(t, Mode::Quiet, true, true, false), None);
    }
}
