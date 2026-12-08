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
    pub success: Hsla,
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
            text_muted: rgb(0x939393).into(),
            accent: rgb(0x0a84ff).into(),
            danger: rgb(0xff453a).into(),
            success: rgb(0x30d158).into(),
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

    /// WCAG 2.x contrast ratio between two opaque colors.
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        fn luminance(c: Hsla) -> f32 {
            let rgb = c.to_rgb();
            let lin = |v: f32| {
                if v <= 0.040_45 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(rgb.r) + 0.7152 * lin(rgb.g) + 0.0722 * lin(rgb.b)
        }
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn text_meets_wcag_aa_on_every_background() {
        let theme = Theme::dark();
        let backgrounds = [
            ("background", theme.background),
            ("surface", theme.surface),
            ("surface_hover", theme.surface_hover),
        ];
        for (fg_name, fg) in [("text", theme.text), ("text_muted", theme.text_muted)] {
            for (bg_name, bg) in backgrounds {
                let ratio = contrast(fg, bg);
                assert!(ratio >= 4.5, "{fg_name} on {bg_name}: {ratio:.2}:1 < 4.5:1");
            }
        }
    }

    /// `static let textMuted = Color(hex: 0x939393)` becomes `("text_muted", 0x939393)`.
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
            success,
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
            ("success", success),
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
