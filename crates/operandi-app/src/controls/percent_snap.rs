//! Percent snapping on drags (Jason 2026-12-14 and 2026-12-29; approved
//! departure, see docs/SPECIFICATION_QUESTIONS.md "PF-12"): a percentage
//! dragged with Ctrl held lands on multiples of 5 %, a tool's value also
//! with Shift on tens. Distances and other values keep their own modifiers
//! (Ctrl slow on hauls, Shift fast and Alt slow on field scrubs).

/// Ctrl: the step, in percent.
pub(crate) const CTRL_PERCENT_STEP: f64 = 5.;
/// Shift: coarse steps, in percent.
pub(crate) const COARSE_PERCENT_STEP: f64 = 10.;

/// The step a percent drag snaps to with `ctrl` or Shift (`coarse`) held,
/// or `None` with neither. Ctrl wins when both are held.
pub(crate) fn step(ctrl: bool, coarse: bool) -> Option<f64> {
    if ctrl {
        Some(CTRL_PERCENT_STEP)
    } else if coarse {
        Some(COARSE_PERCENT_STEP)
    } else {
        None
    }
}

/// `value` (in percent) on the nearest multiple of `step`.
pub(crate) fn snap(value: f64, step: f64) -> f64 {
    (value / step).round() * step
}

/// `value` on Ctrl's nearest step, where one percent is `percent` of the
/// value's own units (0.01 for a 0-1 factor).
pub(crate) fn snap_ctrl(value: f64, percent: f64) -> f64 {
    snap(value / percent, CTRL_PERCENT_STEP) * percent
}

/// Whether a field showing this unit after its number is a percentage.
pub(crate) fn is_percent(suffix: &str) -> bool {
    suffix.trim() == "%"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ctrl_snaps_to_fives_and_shift_to_tens() {
        assert_eq!(step(true, false), Some(5.));
        assert_eq!(step(false, true), Some(10.));
        assert_eq!(step(true, true), Some(5.));
        assert_eq!(step(false, false), None);
        assert_eq!(snap(37.4, 5.), 35.);
        assert_eq!(snap(37.6, 5.), 40.);
        assert_eq!(snap(37.4, 10.), 40.);
        assert_eq!(snap(-14., 10.), -10.);
        assert!((snap_ctrl(0.374, 0.01) - 0.35).abs() < 1e-12);
    }
}
