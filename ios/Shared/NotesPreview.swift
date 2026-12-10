import Foundation
import SwiftUI

/// The one-line notes preview under a task title. The desktop app applies the same rules.
enum NotesPreview {
    enum Span: Equatable {
        case text(String)
        case link(text: String, url: URL)
    }

    /// Text up to the first newline, trimmed. Empty means no preview.
    static func firstLine(_ notes: String) -> String {
        // Split on the unicode scalar so "\r\n" (one Character) still breaks at the "\n".
        let line = notes.unicodeScalars.prefix { $0 != "\n" }
        return String(String.UnicodeScalarView(line)).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// Splits a line into text and links: `[text](http…)` and bare `http(s)://` URLs. No other Markdown.
    static func spans(_ line: String) -> [Span] {
        let chars = Array(line)
        var spans: [Span] = []
        var text = ""
        func flush() {
            if !text.isEmpty {
                spans.append(.text(text))
                text = ""
            }
        }
        var i = 0
        while i < chars.count {
            if chars[i] == "[", let (link, end) = markdownLink(chars, at: i) {
                flush()
                spans.append(link)
                i = end
            } else if startsURL(chars, at: i), let (link, end) = bareURL(chars, at: i) {
                flush()
                spans.append(link)
                i = end
            } else {
                text.append(chars[i])
                i += 1
            }
        }
        flush()
        return spans
    }

    static func attributed(_ line: String) -> AttributedString {
        var result = AttributedString()
        for span in spans(line) {
            switch span {
            case .text(let string):
                result += AttributedString(string)
            case .link(let text, let url):
                var part = AttributedString(text)
                part.link = url
                part.underlineStyle = .single
                part.foregroundColor = Theme.accent
                result += part
            }
        }
        return result
    }

    private static let schemes = [Array("http://"), Array("https://")]

    private static func schemeLength(_ chars: [Character], at i: Int) -> Int? {
        schemes.first { chars[i...].starts(with: $0) }?.count
    }

    private static func markdownLink(_ chars: [Character], at i: Int) -> (Span, Int)? {
        guard let close = chars[(i + 1)...].firstIndex(of: "]"), close > i + 1,
              close + 2 < chars.count, chars[close + 1] == "(",
              let end = chars[(close + 2)...].firstIndex(of: ")"), end > close + 2,
              schemeLength(chars, at: close + 2) != nil
        else { return nil }
        let urlChars = chars[(close + 2)..<end]
        guard !urlChars.contains(where: \.isWhitespace), let url = URL(string: String(urlChars))
        else { return nil }
        return (.link(text: String(chars[(i + 1)..<close]), url: url), end + 1)
    }

    private static func startsURL(_ chars: [Character], at i: Int) -> Bool {
        guard schemeLength(chars, at: i) != nil else { return false }
        return i == 0 || chars[i - 1].isWhitespace || chars[i - 1] == "("
    }

    private static func bareURL(_ chars: [Character], at i: Int) -> (Span, Int)? {
        guard let schemeLength = schemeLength(chars, at: i) else { return nil }
        var end = chars[i...].firstIndex(where: \.isWhitespace) ?? chars.count
        while end > i + schemeLength, ".,;:!?)'\"".contains(chars[end - 1]) { end -= 1 }
        let text = String(chars[i..<end])
        guard end > i + schemeLength, let url = URL(string: text) else { return nil }
        return (.link(text: text, url: url), end)
    }
}
