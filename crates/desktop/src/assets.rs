use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

/// Icon paths, as `svg().path(..)` takes them.
pub const CALENDAR: &str = "icons/calendar.svg";
pub const INBOX: &str = "icons/inbox.svg";

const FILES: [(&str, &[u8]); 2] = [
    (CALENDAR, include_bytes!("../assets/icons/calendar.svg")),
    (INBOX, include_bytes!("../assets/icons/inbox.svg")),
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
