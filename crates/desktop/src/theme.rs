use gpui::{App, Global, Hsla, rgb};

/// Semantic colors. Views ask for a role, never a hex value, so a palette change happens here only.
/// `ios/Shared/Theme.swift` mirrors these names and values; a test keeps the two in step.
pub struct Theme {
    pub background: Hsla,
    pub surface: Hsla,
    pub surface_hover: Hsla,
    pub border: Hsla,
    pub text: Hsla,
    pub text_muted: Hsla,
    pub accent: Hsla,
    pub danger: Hsla,
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "iOS uses it; the desktop has no priority flag or due swipe yet"
        )
    )]
    pub warning: Hsla,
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
            warning: rgb(0xff9f0a).into(),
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

#[cfg(test)]
mod tests {
    use super::Theme;
    use gpui::{Hsla, rgb};
    use std::collections::BTreeMap;

    /// `static let textMuted = Color(hex: 0x6B6B6B)` becomes `("text_muted", 0x6b6b6b)`.
    fn swift_tokens(source: &str) -> BTreeMap<String, u32> {
        source
            .lines()
            .filter_map(|line| {
                let rest = line.trim().strip_prefix("static let ")?;
                let (name, value) = rest.split_once(" = Color(hex: 0x")?;
                let hex = u32::from_str_radix(value.strip_suffix(')')?, 16).ok()?;
                let snake = name.chars().fold(String::new(), |mut s, c| {
                    if c.is_ascii_uppercase() {
                        s.push('_');
                    }
                    s.push(c.to_ascii_lowercase());
                    s
                });
                Some((snake, hex))
            })
            .collect()
    }

    #[test]
    fn ios_theme_mirrors_desktop_theme() {
        // Destructured so a new field fails to compile until it is listed here.
        let Theme {
            background,
            surface,
            surface_hover,
            border,
            text,
            text_muted,
            accent,
            danger,
            warning,
        } = Theme::dark();
        let desktop: BTreeMap<&str, Hsla> = BTreeMap::from([
            ("background", background),
            ("surface", surface),
            ("surface_hover", surface_hover),
            ("border", border),
            ("text", text),
            ("text_muted", text_muted),
            ("accent", accent),
            ("danger", danger),
            ("warning", warning),
        ]);
        let source = include_str!("../../../ios/Shared/Theme.swift");
        let ios = swift_tokens(source);

        let ios_names: Vec<&str> = ios.keys().map(String::as_str).collect();
        let desktop_names: Vec<&str> = desktop.keys().copied().collect();
        assert_eq!(ios_names, desktop_names);
        for (name, hex) in ios {
            assert_eq!(desktop[name.as_str()], Hsla::from(rgb(hex)), "{name}");
        }
    }
}
