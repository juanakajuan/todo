import SwiftUI
import Testing

@testable import Todo

@Suite struct PriorityFlagTests {
    @Test func flagsUseThemeRoles() {
        #expect(Theme.flag(.high) == Theme.danger)
        #expect(Theme.flag(.medium) == Theme.warning)
        #expect(Theme.flag(.low) == Theme.textMuted)
    }

    /// The accent means "due today" and "done"; a flag in it would read as either.
    @Test(arguments: Priority.allCases) func noFlagUsesTheAccent(priority: Priority) {
        #expect(Theme.flag(priority) != Theme.accent)
    }
}
