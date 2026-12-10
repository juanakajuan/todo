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
    func testListMenuOffersEditAndDelete() throws {
        app.buttons["addList"].tap()
        let name = app.alerts["New List"].textFields.firstMatch
        XCTAssertTrue(name.waitForExistence(timeout: 3))
        name.typeText("Errands")
        app.alerts["New List"].buttons["Create"].tap()

        let list = app.staticTexts["Errands"]
        XCTAssertTrue(list.waitForExistence(timeout: 3))
        list.press(forDuration: 1)
        shot("list-menu")
        XCTAssertTrue(app.buttons["Edit"].waitForExistence(timeout: 3))
        app.buttons["Delete"].tap()

        XCTAssertTrue(app.buttons["Delete List and Tasks"].waitForExistence(timeout: 3))
        app.buttons["Delete List and Tasks"].tap()
        XCTAssertTrue(list.waitForNonExistence(timeout: 3))
    }

    @MainActor
    func testViewMenuDeletesCompletedTasksAndEditsAndDeletesTheList() throws {
        app.buttons["addList"].tap()
        let name = app.alerts["New List"].textFields.firstMatch
        XCTAssertTrue(name.waitForExistence(timeout: 3))
        name.typeText("Errands")
        app.alerts["New List"].buttons["Create"].tap()
        app.staticTexts["Errands"].tap()

        let quickAdd = app.openAddTask()
        quickAdd.typeText("Stamps\n")
        quickAdd.typeText("Bread\n")
        app.buttons["doneAdding"].tap()
        app.cells.containing(.staticText, identifier: "Stamps").buttons["Mark done"].tap()

        let menu = app.buttons["viewMenu"]
        XCTAssertTrue(menu.waitForExistence(timeout: 5))
        menu.tap()
        shot("view-menu")
        for action in ["Edit List", "Delete List", "Sync Now", "Delete Completed Tasks"] {
            XCTAssertTrue(app.buttons[action].waitForExistence(timeout: 3), "menu lacks \(action)")
        }
        XCTAssertFalse(app.buttons["Sync Now"].isEnabled, "local-only has nothing to sync with")
        app.buttons["Delete Completed Tasks"].tap()
        XCTAssertTrue(app.staticTexts["Stamps"].waitForNonExistence(timeout: 3), "the done task stays")
        XCTAssertTrue(app.staticTexts["Bread"].exists, "an undone task went too")

        menu.tap()
        app.buttons["Edit List"].tap()
        XCTAssertTrue(app.navigationBars["Edit List"].waitForExistence(timeout: 3))
        app.buttons["Cancel"].tap()

        menu.tap()
        app.buttons["Delete List"].tap()
        XCTAssertTrue(app.buttons["Delete List and Tasks"].waitForExistence(timeout: 3))
        shot("view-menu-confirm")
        app.buttons["Delete List and Tasks"].tap()
        XCTAssertTrue(app.buttons["addList"].waitForExistence(timeout: 3), "the deleted list's view stays open")
        XCTAssertFalse(app.staticTexts["Errands"].exists)
    }

    @MainActor
    func testInboxMenuHasNoListActions() throws {
        app.staticTexts["Inbox"].tap()
        let menu = app.buttons["viewMenu"]
        XCTAssertTrue(menu.waitForExistence(timeout: 3))
        menu.tap()
        XCTAssertTrue(app.buttons["Delete Completed Tasks"].waitForExistence(timeout: 3))
        XCTAssertFalse(app.buttons["Delete Completed Tasks"].isEnabled, "nothing is done yet")
        XCTAssertFalse(app.buttons["Edit List"].exists)
        XCTAssertFalse(app.buttons["Delete List"].exists)
    }

    @MainActor
    func testTaskMenuOffersDoneDueEditAndDelete() throws {
        app.staticTexts["Inbox"].tap()
        let quickAdd = app.openAddTask()
        quickAdd.typeText("Water plants\n")
        app.buttons["doneAdding"].tap()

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
        app.buttons["Done"].tap()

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
