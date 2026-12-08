import XCTest

/// A long press offers every action a swipe does, on lists and on tasks. Needs no server.
final class ContextMenuTests: XCTestCase {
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
    func testListMenuOffersRenameAndDelete() throws {
        app.buttons["addList"].tap()
        let name = app.alerts["New List"].textFields.firstMatch
        XCTAssertTrue(name.waitForExistence(timeout: 3))
        name.typeText("Errands")
        app.alerts["New List"].buttons["Create"].tap()

        let list = app.staticTexts["Errands"]
        XCTAssertTrue(list.waitForExistence(timeout: 3))
        list.press(forDuration: 1)
        shot("list-menu")
        XCTAssertTrue(app.buttons["Rename"].waitForExistence(timeout: 3))
        app.buttons["Delete"].tap()

        XCTAssertTrue(app.buttons["Delete List and Tasks"].waitForExistence(timeout: 3))
        app.buttons["Delete List and Tasks"].tap()
        XCTAssertTrue(list.waitForNonExistence(timeout: 3))
    }

    @MainActor
    func testTaskMenuOffersDoneDueEditAndDelete() throws {
        app.staticTexts["Inbox"].tap()
        let quickAdd = app.textFields["quickAdd"]
        XCTAssertTrue(quickAdd.waitForExistence(timeout: 5))
        quickAdd.tap()
        quickAdd.typeText("Water plants\n")
        app.navigationBars.firstMatch.tap()

        let title = app.staticTexts["Water plants"]
        XCTAssertTrue(title.waitForExistence(timeout: 3))

        title.press(forDuration: 1)
        shot("task-menu")
        for action in ["Done", "Due", "Edit", "Delete"] {
            XCTAssertTrue(app.buttons[action].waitForExistence(timeout: 3), "menu lacks \(action)")
        }
        app.buttons["Done"].tap()
        XCTAssertTrue(app.buttons["Mark not done"].waitForExistence(timeout: 3))

        title.press(forDuration: 1)
        app.buttons["Edit"].tap()
        XCTAssertTrue(app.navigationBars["Edit Task"].waitForExistence(timeout: 3))
        app.buttons["Cancel"].tap()

        title.press(forDuration: 1)
        app.buttons["Due"].tap()
        XCTAssertTrue(app.navigationBars["Due"].waitForExistence(timeout: 3))
        app.buttons["Cancel"].tap()

        title.press(forDuration: 1)
        app.buttons["Delete"].tap()
        XCTAssertTrue(title.waitForNonExistence(timeout: 3))
    }

    /// Saves a screenshot when `TEST_RUNNER_SHOT_DIR` is set.
    @MainActor
    private func shot(_ name: String) {
        guard let dir = ProcessInfo.processInfo.environment["SHOT_DIR"] else { return }
        sleep(1)  // let the menu finish animating in
        let png = XCUIScreen.main.screenshot().pngRepresentation
        try? png.write(to: URL(fileURLWithPath: dir).appendingPathComponent("\(name).png"))
    }
}
