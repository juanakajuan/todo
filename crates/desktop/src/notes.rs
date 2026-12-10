//! The first line of a task's notes, shown under its title: where it ends, which parts are
//! links, and how an edit of it keeps the rest of the notes.

/// The text up to the first newline, without a trailing `\r`, trimmed. Empty means no row.
pub fn first_line(notes: &str) -> &str {
    notes.split('\n').next().unwrap_or("").trim()
}

/// A piece of a notes line.
#[derive(Debug, PartialEq, Eq)]
pub enum Span<'a> {
    Text(&'a str),
    Link { text: &'a str, url: &'a str },
}

const TRAILING: &[char] = &['.', ',', ';', ':', '!', '?', ')', '\'', '"'];

fn is_web(s: &str) -> bool {
    s.starts_with("http://") || s.starts_with("https://")
}

/// `[text](url)` at the start of `s`: the link and the bytes it takes.
fn markdown_link(s: &str) -> Option<(Span<'_>, usize)> {
    let rest = s.strip_prefix('[')?;
    let close = rest.find(']')?;
    let text = &rest[..close];
    let after = rest[close + 1..].strip_prefix('(')?;
    let end = after.find(')')?;
    let url = &after[..end];
    let valid =
        !text.is_empty() && !url.is_empty() && !url.contains(char::is_whitespace) && is_web(url);
    valid.then_some((Span::Link { text, url }, 1 + close + 2 + end + 1))
}

/// A bare URL at the start of `s`: the link and the bytes it takes.
fn bare_link(s: &str) -> Option<(Span<'_>, usize)> {
    if !is_web(s) {
        return None;
    }
    let run = s.find(char::is_whitespace).unwrap_or(s.len());
    let url = s[..run].trim_end_matches(TRAILING);
    let scheme = if url.starts_with("https://") { 8 } else { 7 };
    (url.len() > scheme).then_some((Span::Link { text: url, url }, url.len()))
}

/// Splits a line into text and links. Only `[text](url)` and bare `http(s)` URLs count.
pub fn spans(line: &str) -> Vec<Span<'_>> {
    let mut out = Vec::new();
    let mut text_start = 0;
    let mut prev: Option<char> = None;
    let mut ix = 0;
    while ix < line.len() {
        let rest = &line[ix..];
        let found = match rest.as_bytes()[0] {
            b'[' => markdown_link(rest),
            b'h' if prev.is_none_or(|c| c.is_whitespace() || c == '(') => bare_link(rest),
            _ => None,
        };
        if let Some((link, len)) = found {
            if text_start < ix {
                out.push(Span::Text(&line[text_start..ix]));
            }
            out.push(link);
            ix += len;
            text_start = ix;
            prev = line[..ix].chars().next_back();
        } else {
            let c = rest.chars().next().expect("ix is inside the line");
            prev = Some(c);
            ix += c.len_utf8();
        }
    }
    if text_start < line.len() {
        out.push(Span::Text(&line[text_start..]));
    }
    out
}

/// `notes` with its first line replaced by the trimmed `line`. An empty `line` removes the
/// first line. The rest of the notes stays.
pub fn replace_first_line(notes: &str, line: &str) -> String {
    let rest = notes.split_once('\n').map(|(_, rest)| rest);
    match (line.trim(), rest) {
        ("", rest) => rest.unwrap_or("").to_owned(),
        (line, Some(rest)) => format!("{line}\n{rest}"),
        (line, None) => line.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link<'a>(text: &'a str, url: &'a str) -> Span<'a> {
        Span::Link { text, url }
    }

    #[test]
    fn first_line_stops_at_the_newline_and_trims() {
        assert_eq!(first_line(""), "");
        assert_eq!(first_line("  one  \ntwo"), "one");
        assert_eq!(first_line("one\r\ntwo"), "one");
        assert_eq!(first_line("\nlater"), "");
    }

    #[test]
    fn plain_text_is_one_span() {
        assert_eq!(spans("héllo wörld ✓"), [Span::Text("héllo wörld ✓")]);
        assert!(spans("").is_empty());
    }

    #[test]
    fn markdown_link_becomes_a_link() {
        assert_eq!(
            spans("see [the docs](https://a.dev/x?q=1) now"),
            [
                Span::Text("see "),
                link("the docs", "https://a.dev/x?q=1"),
                Span::Text(" now")
            ]
        );
    }

    #[test]
    fn markdown_link_needs_text_a_web_url_and_no_space() {
        for line in ["[a](file:///x)", "[a](ftp://x.com)", "[a]()", "[a]"] {
            assert_eq!(spans(line), [Span::Text(line)], "{line}");
        }
        // The bare-URL rule still finds a URL after `(`.
        assert_eq!(
            spans("[](https://x.com)"),
            [
                Span::Text("[]("),
                link("https://x.com", "https://x.com"),
                Span::Text(")")
            ]
        );
        assert_eq!(
            spans("[a](https://x.com/a b)"),
            [
                Span::Text("[a]("),
                link("https://x.com/a", "https://x.com/a"),
                Span::Text(" b)")
            ]
        );
    }

    #[test]
    fn unclosed_brackets_are_text() {
        assert_eq!(spans("[open"), [Span::Text("[open")]);
        assert_eq!(
            spans("[a](https://x.com"),
            [Span::Text("[a]("), link("https://x.com", "https://x.com")]
        );
    }

    #[test]
    fn bare_url_is_a_link_with_its_url_as_text() {
        assert_eq!(
            spans("go http://x.com/a now"),
            [
                Span::Text("go "),
                link("http://x.com/a", "http://x.com/a"),
                Span::Text(" now")
            ]
        );
    }

    #[test]
    fn trailing_punctuation_goes_back_to_text() {
        assert_eq!(
            spans("read https://x.com/a."),
            [
                Span::Text("read "),
                link("https://x.com/a", "https://x.com/a"),
                Span::Text(".")
            ]
        );
        assert_eq!(
            spans("https://x.com?!\")"),
            [link("https://x.com", "https://x.com"), Span::Text("?!\")")]
        );
    }

    #[test]
    fn a_url_in_parentheses_is_a_link_without_the_paren() {
        assert_eq!(
            spans("(https://x.com)"),
            [
                Span::Text("("),
                link("https://x.com", "https://x.com"),
                Span::Text(")")
            ]
        );
    }

    #[test]
    fn a_bare_url_must_follow_a_space_or_paren() {
        assert_eq!(spans("xhttps://x.com"), [Span::Text("xhttps://x.com")]);
    }

    #[test]
    fn a_scheme_alone_is_text() {
        assert_eq!(spans("https://"), [Span::Text("https://")]);
        assert_eq!(spans("go http:// now"), [Span::Text("go http:// now")]);
        assert_eq!(spans("https://."), [Span::Text("https://.")]);
    }

    #[test]
    fn several_links_and_unicode_keep_their_order() {
        assert_eq!(
            spans("é [a](https://a.io) ü https://b.io ✓"),
            [
                Span::Text("é "),
                link("a", "https://a.io"),
                Span::Text(" ü "),
                link("https://b.io", "https://b.io"),
                Span::Text(" ✓")
            ]
        );
    }

    #[test]
    fn replace_first_line_keeps_the_rest() {
        assert_eq!(
            replace_first_line("old\nmore\nlines", "  new "),
            "new\nmore\nlines"
        );
        assert_eq!(replace_first_line("old", "new"), "new");
        assert_eq!(replace_first_line("", "new"), "new");
    }

    #[test]
    fn an_empty_line_removes_the_first_line() {
        assert_eq!(replace_first_line("old\nmore", " "), "more");
        assert_eq!(replace_first_line("old", ""), "");
        assert_eq!(replace_first_line("", ""), "");
    }
}
