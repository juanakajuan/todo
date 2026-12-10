import XCTest

extension XCUIApplication {
    /// The app opens on Today, pushed over the lists screen. Goes Back to the lists if needed.
    @MainActor
    func showLists() {
        if buttons["addList"].waitForExistence(timeout: 5) { return }
        // The view menu also sits in the bar; Back is the other button.
        navigationBars.buttons.matching(NSPredicate(format: "identifier != 'viewMenu'")).firstMatch.tap()
        XCTAssertTrue(buttons["addList"].waitForExistence(timeout: 5), "Back did not reach the lists")
    }

    /// Taps the Add task row at the end of the list and returns the new-task field it becomes.
    @MainActor
    func openAddTask() -> XCUIElement {
        let row = buttons["addTask"]
        XCTAssertTrue(row.waitForExistence(timeout: 5), "no Add task row:\n\(debugDescription)")
        row.tap()
        let field = textFields["quickAdd"]
        XCTAssertTrue(field.waitForExistence(timeout: 3), "the Add task row did not open")
        return field
    }
}
