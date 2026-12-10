import Foundation
import Testing

@testable import Todo

/// A row names its list only where the view isn't that list (issue #23).
@Suite struct ListLabelTests {
    private let inbox = WireID.inbox.uuid
    private let work = UUID()

    @Test func sameListHasNoLabel() {
        #expect(listLabel(home: work, viewing: work) == nil)
        #expect(listLabel(home: inbox, viewing: inbox) == nil)
    }

    @Test func otherListIsNamed() {
        #expect(listLabel(home: work, viewing: inbox) == work)
        #expect(listLabel(home: inbox, viewing: work) == inbox)
    }

    @Test func missingListLabelsAsInbox() {
        let gone = UUID()
        let homeID = home(of: gone, liveLists: [work])
        #expect(listLabel(home: homeID, viewing: work) == inbox)
        #expect(listLabel(home: homeID, viewing: inbox) == nil)
    }

    @Test func emojiGoesBeforeTheName() {
        #expect(listTitle(name: "Home", emoji: "🧺") == "🧺 Home")
        #expect(listTitle(name: "Home", emoji: nil) == "Home")
    }

    @Test func emojiFieldKeepsOneCharacter() {
        #expect(normalizedEmoji("") == nil)
        #expect(normalizedEmoji("  ") == nil)
        #expect(normalizedEmoji("🧺🏠") == "🧺")
        #expect(normalizedEmoji("🇸🇪x") == "🇸🇪")
        #expect(normalizedEmoji("A") == nil)
        #expect(normalizedEmoji("é") == nil)
        #expect(normalizedEmoji("1️⃣") == nil)
    }

    @Test func todayNamesEveryList() {
        #expect(listLabel(home: inbox, viewing: nil) == inbox)
        #expect(listLabel(home: work, viewing: nil) == work)
    }
}
