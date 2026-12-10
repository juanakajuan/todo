//! The text form of a list's name: `[emoji] name [#colour]`, for example `🧺 Chores #blue`.
//! The new-list and rename inputs hold this text, and `parse` turns it into the stored fields.

use std::{fmt, str::FromStr};

use todo_core::{List, ListColor};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListSpec {
    pub name: String,
    pub emoji: Option<String>,
    pub color: Option<ListColor>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListNameError {
    EmptyName,
    UnknownColor(String),
}

impl fmt::Display for ListNameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyName => write!(f, "A list needs a name"),
            Self::UnknownColor(word) => {
                let valid: Vec<&str> = ListColor::ALL.iter().map(|c| c.name()).collect();
                write!(
                    f,
                    "Unknown colour #{word}. Use {}, or # for none",
                    valid.join(", ")
                )
            }
        }
    }
}

/// An emoji token has only characters that are not ASCII and not letters or digits. That
/// covers joiners, flags and variation selectors, which are not letters.
fn is_emoji(token: &str) -> bool {
    token.chars().all(|c| !c.is_ascii() && !c.is_alphanumeric())
}

/// Splits a trailing `#word` token off `text`. `Some("")` is a bare `#`.
fn split_color_token(text: &str) -> (&str, Option<&str>) {
    let text = text.trim_end();
    match text.rsplit_once(char::is_whitespace) {
        Some((rest, last)) if last.starts_with('#') => (rest, Some(&last[1..])),
        None if text.starts_with('#') => ("", Some(&text[1..])),
        _ => (text, None),
    }
}

pub fn parse(text: &str) -> Result<ListSpec, ListNameError> {
    let (rest, word) = split_color_token(text);
    let color = match word {
        None | Some("") => None,
        Some(word) => Some(
            ListColor::from_str(&word.to_lowercase())
                .map_err(|()| ListNameError::UnknownColor(word.to_owned()))?,
        ),
    };
    let mut tokens = rest.split_whitespace().peekable();
    let emoji = tokens.next_if(|t| is_emoji(t)).map(str::to_owned);
    let name = tokens.collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err(ListNameError::EmptyName);
    }
    Ok(ListSpec { name, emoji, color })
}

/// The colour the input's trailing `#word` names now, if it names one.
pub fn color_of(text: &str) -> Option<ListColor> {
    let (_, word) = split_color_token(text);
    ListColor::from_str(&word?.to_lowercase()).ok()
}

/// The inverse of `parse`: the text that parses back to this list's name, emoji and colour.
pub fn format(list: &List) -> String {
    let mut text = String::new();
    if let Some(emoji) = &list.emoji {
        text.push_str(emoji);
        text.push(' ');
    }
    text.push_str(&list.name);
    if let Some(color) = list.color {
        text.push_str(" #");
        text.push_str(color.name());
    }
    text
}

/// `text` with its trailing `#colour` replaced by `color`, or removed for `None`.
pub fn with_color(text: &str, color: Option<ListColor>) -> String {
    let (rest, _) = split_color_token(text);
    match color {
        Some(color) => format!("{rest} #{}", color.name()).trim_start().to_owned(),
        None => rest.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(name: &str, emoji: Option<&str>, color: Option<ListColor>) -> ListSpec {
        ListSpec {
            name: name.into(),
            emoji: emoji.map(Into::into),
            color,
        }
    }

    #[test]
    fn parses_name_emoji_and_colour() {
        assert_eq!(parse("Home"), Ok(spec("Home", None, None)));
        assert_eq!(
            parse("🧺 Chores #blue"),
            Ok(spec("Chores", Some("🧺"), Some(ListColor::Blue)))
        );
        assert_eq!(
            parse("  Side  projects   #Red "),
            Ok(spec("Side projects", None, Some(ListColor::Red)))
        );
    }

    #[test]
    fn emoji_covers_joiners_flags_and_variation_selectors() {
        for emoji in ["👨‍👩‍👧", "🇨🇦", "❤️"] {
            assert_eq!(
                parse(&format!("{emoji} Name")),
                Ok(spec("Name", Some(emoji), None))
            );
        }
    }

    #[test]
    fn a_word_is_not_an_emoji() {
        assert_eq!(parse("Café Work"), Ok(spec("Café Work", None, None)));
        assert_eq!(parse("2026 plans"), Ok(spec("2026 plans", None, None)));
    }

    #[test]
    fn a_bare_hash_means_no_colour() {
        assert_eq!(parse("Home #"), Ok(spec("Home", None, None)));
    }

    #[test]
    fn errors_name_the_problem() {
        assert_eq!(parse(""), Err(ListNameError::EmptyName));
        assert_eq!(parse("🧺"), Err(ListNameError::EmptyName));
        assert_eq!(parse("#blue"), Err(ListNameError::EmptyName));
        assert_eq!(
            parse("Home #nope"),
            Err(ListNameError::UnknownColor("nope".into()))
        );
        let message = parse("Home #nope").unwrap_err().to_string();
        assert!(
            message.contains("#nope") && message.contains("blue"),
            "{message}"
        );
    }

    #[test]
    fn format_inverts_parse() {
        for text in ["Home", "🧺 Chores #blue", "Work #grey", "🇨🇦 Trip"] {
            let parsed = parse(text).unwrap();
            let mut list = List::new(parsed.name);
            list.emoji = parsed.emoji;
            list.color = parsed.color;
            assert_eq!(format(&list), text);
        }
    }

    #[test]
    fn with_color_rewrites_the_suffix() {
        assert_eq!(with_color("Home", Some(ListColor::Teal)), "Home #teal");
        assert_eq!(with_color("Home #red", Some(ListColor::Teal)), "Home #teal");
        assert_eq!(with_color("Home #re", None), "Home");
        assert_eq!(with_color("", Some(ListColor::Blue)), "#blue");
    }
}
