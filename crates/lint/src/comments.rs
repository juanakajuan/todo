#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Rust,
    Swift,
}

impl Lang {
    pub fn of(path: &str) -> Option<Lang> {
        match path.rsplit_once('.')?.1 {
            "rs" => Some(Lang::Rust),
            "swift" => Some(Lang::Swift),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Doc,
    Plain,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Comment {
    pub line: usize,
    pub kind: Kind,
    pub text: String,
}

impl Comment {
    pub fn allowed(&self) -> bool {
        self.kind == Kind::Doc || self.text.contains("http://") || self.text.contains("https://")
    }
}

pub fn comments(src: &str, lang: Lang) -> Vec<Comment> {
    let mut lexer = Lexer {
        chars: src.chars().collect(),
        pos: 0,
        line: 1,
        lang,
        out: Vec::new(),
    };
    lexer.code(false);
    lexer.out
}

struct Lexer {
    chars: Vec<char>,
    pos: usize,
    line: usize,
    lang: Lang,
    out: Vec<Comment>,
}

impl Lexer {
    fn peek(&self, ahead: usize) -> Option<char> {
        self.chars.get(self.pos + ahead).copied()
    }

    fn at(&self, text: &str) -> bool {
        self.at_from(0, text)
    }

    fn at_from(&self, from: usize, text: &str) -> bool {
        text.chars()
            .enumerate()
            .all(|(i, c)| self.peek(from + i) == Some(c))
    }

    fn bump(&mut self) {
        if self.peek(0) == Some('\n') {
            self.line += 1;
        }
        self.pos += 1;
    }

    fn bump_n(&mut self, n: usize) {
        for _ in 0..n {
            self.bump();
        }
    }

    fn hashes_from(&self, start: usize) -> usize {
        self.chars
            .get(self.pos + start..)
            .map_or(0, |rest| rest.iter().take_while(|&&c| c == '#').count())
    }

    fn code(&mut self, interpolation: bool) {
        let mut depth = 0usize;
        while let Some(c) = self.peek(0) {
            match c {
                '/' if self.peek(1) == Some('/') => self.line_comment(),
                '/' if self.peek(1) == Some('*') => self.block_comment(),
                '"' => self.string(0),
                '#' if self.lang == Lang::Swift => {
                    let hashes = self.hashes_from(0);
                    if self.peek(hashes) == Some('"') {
                        self.bump_n(hashes);
                        self.string(hashes);
                    } else {
                        self.bump_n(hashes);
                    }
                }
                'r' if self.lang == Lang::Rust && self.starts_raw() => self.rust_raw(),
                '\'' if self.lang == Lang::Rust => self.char_or_lifetime(),
                '(' if interpolation => {
                    depth += 1;
                    self.bump();
                }
                ')' if interpolation => {
                    self.bump();
                    if depth == 0 {
                        return;
                    }
                    depth -= 1;
                }
                _ => self.bump(),
            }
        }
    }

    fn line_kind(&self, from: usize) -> Option<Kind> {
        if !self.at_from(from, "//") {
            None
        } else if (self.at_from(from, "///") && !self.at_from(from, "////"))
            || self.at_from(from, "//!")
        {
            Some(Kind::Doc)
        } else {
            Some(Kind::Plain)
        }
    }

    fn line_comment(&mut self) {
        let line = self.line;
        let kind = self.line_kind(0);
        let start = self.pos;
        loop {
            while self.peek(0).is_some_and(|c| c != '\n') {
                self.bump();
            }
            let indent = (1..self.chars.len() - self.pos)
                .take_while(|&i| matches!(self.peek(i), Some(' ' | '\t')))
                .count();
            if self.peek(0) != Some('\n') || self.line_kind(1 + indent) != kind {
                break;
            }
            self.bump_n(1 + indent);
        }
        self.push(line, kind.unwrap_or(Kind::Plain), start);
    }

    fn block_comment(&mut self) {
        let line = self.line;
        let kind = if (self.at("/**") && !self.at("/***") && !self.at("/**/")) || self.at("/*!") {
            Kind::Doc
        } else {
            Kind::Plain
        };
        let start = self.pos;
        self.bump_n(2);
        let mut depth = 1;
        while depth > 0 && self.peek(0).is_some() {
            if self.at("/*") {
                depth += 1;
                self.bump_n(2);
            } else if self.at("*/") {
                depth -= 1;
                self.bump_n(2);
            } else {
                self.bump();
            }
        }
        self.push(line, kind, start);
    }

    fn push(&mut self, line: usize, kind: Kind, start: usize) {
        let text = self.chars[start..self.pos].iter().collect();
        self.out.push(Comment { line, kind, text });
    }

    fn string(&mut self, hashes: usize) {
        let quotes = if self.lang == Lang::Swift && self.at("\"\"\"") {
            3
        } else {
            1
        };
        self.bump_n(quotes);
        let close: String = "\"".repeat(quotes) + &"#".repeat(hashes);
        let escape: String = "\\".to_string() + &"#".repeat(hashes);
        while self.peek(0).is_some() {
            if self.at(&close) {
                self.bump_n(close.len());
                return;
            }
            if self.at(&escape) {
                self.bump_n(escape.len());
                if self.lang == Lang::Swift && self.peek(0) == Some('(') {
                    self.bump();
                    self.code(true);
                } else {
                    self.bump();
                }
            } else {
                self.bump();
            }
        }
    }

    fn starts_raw(&self) -> bool {
        let after_ident = self.pos > 0
            && self.chars[self.pos - 1].is_alphanumeric()
            && self.chars[self.pos - 1] != 'b'
            && self.chars[self.pos - 1] != 'c';
        let hashes = self.hashes_from(1);
        !after_ident && self.peek(1 + hashes) == Some('"')
    }

    fn rust_raw(&mut self) {
        let hashes = self.hashes_from(1);
        self.bump_n(2 + hashes);
        let close: String = "\"".to_string() + &"#".repeat(hashes);
        while self.peek(0).is_some() && !self.at(&close) {
            self.bump();
        }
        self.bump_n(close.len());
    }

    fn char_or_lifetime(&mut self) {
        if self.peek(1) == Some('\\') {
            self.bump_n(3);
            while self.peek(0).is_some_and(|c| c != '\'') {
                self.bump();
            }
            self.bump();
        } else if self.peek(2) == Some('\'') {
            self.bump_n(3);
        } else {
            self.bump();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, Lang, comments};

    fn found(src: &str, lang: Lang) -> Vec<(usize, Kind)> {
        comments(src, lang)
            .into_iter()
            .map(|c| (c.line, c.kind))
            .collect()
    }

    #[test]
    fn finds_plain_and_doc_comments() {
        let src = "/// doc\n\n//! inner\n// plain\n\n//// banner\nfn a() {} /* block */\n/** doc block */\n";
        assert_eq!(
            found(src, Lang::Rust),
            [
                (1, Kind::Doc),
                (3, Kind::Doc),
                (4, Kind::Plain),
                (6, Kind::Plain),
                (7, Kind::Plain),
                (8, Kind::Doc),
            ]
        );
    }

    #[test]
    fn nested_block_ends_at_its_own_close() {
        assert_eq!(
            found("/* a /* b */ c */ x // d", Lang::Rust),
            [(1, Kind::Plain), (1, Kind::Plain)]
        );
    }

    #[test]
    fn rust_strings_hide_slashes() {
        let src = concat!(
            "let a = \"http://x // y\";\n",
            "let b = \"esc \\\" // still string\";\n",
            "let c = r#\"raw \" // raw\"#;\n",
            "let d = br\"// bytes\";\n",
            "let e = '\"'; let f = '\\''; fn g<'a>(x: &'a str) {}\n",
        );
        assert_eq!(found(src, Lang::Rust), []);
    }

    #[test]
    fn swift_strings_hide_slashes() {
        let src = concat!(
            "let a = \"https://x\"\n",
            "let b = \"\"\"\n  // in a multiline string\n  \"\"\"\n",
            "let c = #\"raw \" // raw\"#\n",
            "let d = \"\\(f(\"//\")) and \\(g(x))\" // after\n",
            "#if DEBUG\n",
        );
        assert_eq!(found(src, Lang::Swift), [(6, Kind::Plain)]);
    }

    #[test]
    fn adjacent_line_comments_are_one_comment() {
        let src = "// one\n    // two\n\n// three\n/// doc\n";
        let found: Vec<(usize, Kind, String)> = comments(src, Lang::Rust)
            .into_iter()
            .map(|c| (c.line, c.kind, c.text))
            .collect();
        assert_eq!(
            found,
            [
                (1, Kind::Plain, "// one\n    // two".to_string()),
                (4, Kind::Plain, "// three".to_string()),
                (5, Kind::Doc, "/// doc".to_string()),
            ]
        );
    }

    #[test]
    fn a_link_allows_a_plain_comment() {
        let src = "// GPUI drops the title: https://github.com/zed-industries/zed/issues/1\n\n// narration\n";
        let allowed: Vec<bool> = comments(src, Lang::Rust)
            .iter()
            .map(super::Comment::allowed)
            .collect();
        assert_eq!(allowed, [true, false]);
    }
}
