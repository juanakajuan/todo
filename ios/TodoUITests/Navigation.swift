import XCTest

extension XCUIApplication {
    /// The app opens on Today, pushed over the lists screen. Goes Back to the lists if needed.
    @MainActor
    func showLists() {
        if buttons["addList"].waitForExistence(timeout: 5) { return }
        navigationBars.buttons.firstMatch.tap()
        XCTAssertTrue(buttons["addList"].waitForExistence(timeout: 5), "Back did not reach the lists")
    }
}
