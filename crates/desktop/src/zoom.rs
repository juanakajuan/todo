//! The UI scale. Every size in the app is in rems, so the window's rem size scales it all.

use gpui::{Pixels, Rems, px, rems};

/// The zoom steps, in percent. `secondary-=` and `secondary--` move one step.
const STEPS: [u16; 8] = [80, 90, 100, 110, 125, 150, 175, 200];
const DEFAULT_STEP: usize = 2;

/// The rem size at 100%, the size GPUI uses by default.
const BASE_REM: f32 = 16.;

/// One of the zoom `STEPS`. No other value can exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Zoom(usize);

impl Default for Zoom {
    fn default() -> Self {
        Self(DEFAULT_STEP)
    }
}

impl Zoom {
    /// The next step up, or this one at the top.
    pub fn zoomed_in(self) -> Self {
        Self((self.0 + 1).min(STEPS.len() - 1))
    }

    /// The next step down, or this one at the bottom.
    pub fn zoomed_out(self) -> Self {
        Self(self.0.saturating_sub(1))
    }

    pub fn percent(self) -> u16 {
        STEPS[self.0]
    }

    /// The window's rem size at this zoom.
    pub fn rem_size(self) -> Pixels {
        px(BASE_REM * f32::from(self.percent()) / 100.)
    }

    /// Reads the stored form, the percent as digits. `None` for anything that is not a step.
    pub fn parse(text: &str) -> Option<Self> {
        let percent: u16 = text.trim().parse().ok()?;
        STEPS.iter().position(|&p| p == percent).map(Self)
    }

    /// The stored form, which `parse` reads back.
    pub fn to_setting(self) -> String {
        self.percent().to_string()
    }
}

/// A length given in pixels at 100%, as a rem, so it scales with the zoom.
pub fn rem(px: f32) -> Rems {
    rems(px / BASE_REM)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_100_percent_with_gpuis_rem_size() {
        assert_eq!(Zoom::default().percent(), 100);
        assert_eq!(Zoom::default().rem_size(), px(16.));
    }

    #[test]
    fn zooming_walks_the_steps_and_stops_at_the_ends() {
        let mut zoom = Zoom::default();
        let mut seen = vec![zoom.percent()];
        for _ in 0..10 {
            zoom = zoom.zoomed_in();
            seen.push(zoom.percent());
        }
        assert_eq!(seen[..7], [100, 110, 125, 150, 175, 200, 200]);
        for _ in 0..10 {
            zoom = zoom.zoomed_out();
        }
        assert_eq!(zoom.percent(), 80);
        assert_eq!(zoom.zoomed_out().percent(), 80);
    }

    #[test]
    fn the_rem_size_follows_the_percent() {
        assert_eq!(Zoom::parse("150").unwrap().rem_size(), px(24.));
        assert_eq!(Zoom::parse("80").unwrap().rem_size(), px(12.8));
    }

    #[test]
    fn the_setting_round_trips_and_rejects_other_values() {
        for step in STEPS {
            let zoom = Zoom::parse(&step.to_string()).unwrap();
            assert_eq!(Zoom::parse(&zoom.to_setting()), Some(zoom));
        }
        for bad in ["", "abc", "0", "105", "-100", "100%"] {
            assert_eq!(Zoom::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn rem_converts_pixels_at_100_percent() {
        assert_eq!(rem(16.), rems(1.));
        assert_eq!(rem(24.).to_pixels(px(16.)), px(24.));
    }
}
