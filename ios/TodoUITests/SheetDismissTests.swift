import XCTest

/// Swiping a sheet down never loses what was typed. Needs no server.
final class SheetDismissTests: XCTestCase {
    private var app: XCUIApplication!

    @MainActor
    override func setUp() async throws {
        continueAfterFailure = false
        app = XCUIApplication()
        app.launchEnvironment["TODO_IN_MEMORY"] = "1"
        app.launch()
        app.showLists()
    }

    @MainActor
    func testSettingsKeepsTheURLOnSwipeDown() throws {
        openSettings()
        let field = app.textFields["serverURL"]
        clear(field)
        field.typeText("example.invalid:8787")
        swipeDown(app.navigationBars["Settings"])
        XCTAssertTrue(app.navigationBars["Settings"].waitForNonExistence(timeout: 3))

        openSettings()
        XCTAssertEqual(app.textFields["serverURL"].value as? String, "example.invalid:8787")

        // Leave the simulator local-only for the other tests.
        clear(app.textFields["serverURL"])
        app.buttons["Done"].tap()
        openSettings()
        XCTAssertEqual(app.textFields["serverURL"].placeholderValue, app.textFields["serverURL"].value as? String)
        app.buttons["Done"].tap()
    }

    @MainActor
    func testEditTaskStaysOpenOnSwipeDownWithUnsavedEdits() throws {
        app.staticTexts["Inbox"].tap()
        let quickAdd = app.textFields["quickAdd"]
        XCTAssertTrue(quickAdd.waitForExistence(timeout: 5))
        quickAdd.tap()
        quickAdd.typeText("Call mum\n")
        app.navigationBars.firstMatch.tap()

        let edit = app.navigationBars["Edit Task"]
        app.staticTexts["Call mum"].tap()
        XCTAssertTrue(edit.waitForExistence(timeout: 3))
        swipeDown(edit)
        XCTAssertTrue(edit.waitForNonExistence(timeout: 3), "an untouched sheet still swipes away")

        app.staticTexts["Call mum"].tap()
        XCTAssertTrue(edit.waitForExistence(timeout: 3))
        app.textFields["editTitle"].tap()
        app.textFields["editTitle"].typeText(" back")
        swipeDown(edit)
        sleep(1)
        XCTAssertTrue(edit.exists, "a changed draft does not swipe away")
        XCTAssertEqual(app.textFields["editTitle"].value as? String, "Call mum back")

        app.buttons["Save"].tap()
        XCTAssertTrue(app.staticTexts["Call mum back"].waitForExistence(timeout: 3))
    }

    @MainActor
    private func openSettings() {
        app.buttons["settings"].tap()
        XCTAssertTrue(app.textFields["serverURL"].waitForExistence(timeout: 3))
    }

    @MainActor
    private func clear(_ field: XCUIElement) {
        field.tap()
        let text = field.value as? String ?? ""
        guard text != field.placeholderValue else { return }
        field.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: text.count))
    }

    /// Drags the sheet by its navigation bar to the bottom of the screen.
    @MainActor
    private func swipeDown(_ bar: XCUIElement) {
        let start = bar.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        let end = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.95))
        start.press(forDuration: 0.05, thenDragTo: end)
    }
}
