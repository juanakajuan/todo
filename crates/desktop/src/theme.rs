use gpui::{App, Global, Hsla, rgb};

/// Semantic colors. Views ask for a role, never a hex value, so a palette change happens here only.
/// The iOS app will mirror these names in its asset catalog.
pub struct Theme {
    pub background: Hsla,
    pub surface: Hsla,
    pub surface_hover: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    pub danger: Hsla,
}

impl Global for Theme {}

impl Theme {
    pub fn dark() -> Self {
        Self {
            background: rgb(0x161616).into(),
            surface: rgb(0x1f1f1f).into(),
            surface_hover: rgb(0x292929).into(),
            border: rgb(0x333333).into(),
            text: rgb(0xe6e6e6).into(),
            text_muted: rgb(0x6b6b6b).into(),
            accent: rgb(0x0a84ff).into(),
            danger: rgb(0xff453a).into(),
        }
    }
}

pub trait ActiveTheme {
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}
