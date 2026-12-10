use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

/// Icon paths, as `svg().path(..)` takes them.
pub const CALENDAR: &str = "icons/calendar.svg";
pub const INBOX: &str = "icons/inbox.svg";
pub const PLUS: &str = "icons/plus.svg";
pub const REPEAT: &str = "icons/repeat.svg";
pub const SIDEBAR: &str = "icons/sidebar.svg";
pub const BACK: &str = "icons/back.svg";
pub const FORWARD: &str = "icons/forward.svg";
pub const MORE: &str = "icons/more.svg";
pub const DISPLAY: &str = "icons/display.svg";
pub const CHECK: &str = "icons/check.svg";
pub const SETTINGS: &str = "icons/settings.svg";

const FILES: [(&str, &[u8]); 11] = [
    (CALENDAR, include_bytes!("../assets/icons/calendar.svg")),
    (INBOX, include_bytes!("../assets/icons/inbox.svg")),
    (PLUS, include_bytes!("../assets/icons/plus.svg")),
    (REPEAT, include_bytes!("../assets/icons/repeat.svg")),
    (SIDEBAR, include_bytes!("../assets/icons/sidebar.svg")),
    (BACK, include_bytes!("../assets/icons/back.svg")),
    (FORWARD, include_bytes!("../assets/icons/forward.svg")),
    (MORE, include_bytes!("../assets/icons/more.svg")),
    (DISPLAY, include_bytes!("../assets/icons/display.svg")),
    (CHECK, include_bytes!("../assets/icons/check.svg")),
    (SETTINGS, include_bytes!("../assets/icons/settings.svg")),
];

/// The icons compiled into the binary. GPUI's `svg()` loads through this.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        Ok(FILES
            .iter()
            .find(|(name, _)| *name == path)
            .map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Ok(FILES
            .iter()
            .filter(|(name, _)| name.starts_with(path))
            .map(|(name, _)| SharedString::from(*name))
            .collect())
    }
}
