import Foundation
import Testing

@testable import Todo

struct NotesPreviewTests {
    private func link(_ text: String, _ url: String) -> NotesPreview.Span {
        .link(text: text, url: URL(string: url)!)
    }

    @Test func firstLineStopsAtNewlineAndTrims() {
        #expect(NotesPreview.firstLine("  one  \ntwo") == "one")
        #expect(NotesPreview.firstLine("one\r\ntwo") == "one")
        #expect(NotesPreview.firstLine("\nsecond") == "")
        #expect(NotesPreview.firstLine("   ") == "")
        #expect(NotesPreview.firstLine("") == "")
    }

    @Test func plainTextAndUnicode() {
        #expect(NotesPreview.spans("café ☕ 日本") == [.text("café ☕ 日本")])
        #expect(NotesPreview.spans("*a* _b_") == [.text("*a* _b_")])
        #expect(NotesPreview.spans("").isEmpty)
    }

    @Test func markdownLink() {
        #expect(NotesPreview.spans("see [docs](https://x.com/a) now")
            == [.text("see "), link("docs", "https://x.com/a"), .text(" now")])
        #expect(NotesPreview.spans("[é日](http://x.com)") == [link("é日", "http://x.com")])
    }

    @Test func multipleLinks() {
        #expect(NotesPreview.spans("[a](https://a.com) and https://b.com [c](http://c.com)")
            == [link("a", "https://a.com"), .text(" and "), link("https://b.com", "https://b.com"),
                .text(" "), link("c", "http://c.com")])
    }

    @Test func invalidMarkdownStaysText() {
        #expect(NotesPreview.spans("[a](file:///x)") == [.text("[a](file:///x)")])
        // The "(" before the URL still makes it a bare link; only the Markdown wrapper is literal.
        #expect(NotesPreview.spans("[](https://x.com)")
            == [.text("[]("), link("https://x.com", "https://x.com"), .text(")")])
        #expect(NotesPreview.spans("[a](https://x.com")
            == [.text("[a]("), link("https://x.com", "https://x.com")])
        #expect(NotesPreview.spans("[a](https://x .com)")
            == [.text("[a]("), link("https://x", "https://x"), .text(" .com)")])
        #expect(NotesPreview.spans("[a]()") == [.text("[a]()")])
    }

    @Test func unclosedBracketBeforeBareURL() {
        #expect(NotesPreview.spans("[a(https://x.com)")
            == [.text("[a("), link("https://x.com", "https://x.com"), .text(")")])
    }

    @Test func bareURLDropsTrailingPunctuation() {
        #expect(NotesPreview.spans("go to https://x.com.")
            == [.text("go to "), link("https://x.com", "https://x.com"), .text(".")])
        #expect(NotesPreview.spans("https://x.com/a?b=1!?")
            == [link("https://x.com/a?b=1", "https://x.com/a?b=1"), .text("!?")])
    }

    @Test func bareURLInParentheses() {
        #expect(NotesPreview.spans("(https://x.com)")
            == [.text("("), link("https://x.com", "https://x.com"), .text(")")])
    }

    @Test func bareURLNeedsBoundaryAndBody() {
        #expect(NotesPreview.spans("xhttps://x.com") == [.text("xhttps://x.com")])
        #expect(NotesPreview.spans("https://") == [.text("https://")])
        #expect(NotesPreview.spans("see https://.") == [.text("see https://.")])
    }

    @Test func attributedHasLinkAndNoEmphasis() {
        let attributed = NotesPreview.attributed("*a* [b](https://x.com)")
        #expect(String(attributed.characters) == "*a* b")
        #expect(attributed.runs.compactMap(\.link) == [URL(string: "https://x.com")!])
    }
}
