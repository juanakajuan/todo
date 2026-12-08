import XCTest

/// The app opens on Today; a task added there, from the Add task row at the end of the list, is
/// due today and lives in Inbox. Needs no server.
final class TodayViewTests: XCTestCase {
    @MainActor
    func testOpensOnTodayAndAddsDueTodayTasks() throws {
        let app = XCUIApplication()
        app.launchEnvironment["TODO_IN_MEMORY"] = "1"
        app.launch()

        XCTAssertTrue(app.navigationBars["Today"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.staticTexts["todaySummary"].label, "✓ 0 tasks")

        let quickAdd = app.openAddTask()
        quickAdd.typeText("Pay rent\n")
        XCTAssertTrue(app.staticTexts["Pay rent"].waitForExistence(timeout: 3))
        XCTAssertEqual(app.staticTexts["todaySummary"].label, "✓ 1 task")
        XCTAssertTrue(quickAdd.exists, "Return keeps the field open for the next task")
        quickAdd.typeText("Call the dentist\n")
        XCTAssertEqual(app.staticTexts["todaySummary"].label, "✓ 2 tasks")
        shot("today-adding")

        app.buttons["doneAdding"].tap()
        let row = app.buttons["addTask"]
        XCTAssertTrue(row.waitForExistence(timeout: 3), "Done closes the field")
        XCTAssertFalse(quickAdd.exists)
        XCTAssertGreaterThan(
            row.frame.minY, app.staticTexts["Pay rent"].frame.maxY, "the row follows the last task")
        shot("today")

        app.showLists()
        shot("lists")
        XCTAssertTrue(app.staticTexts["Today"].exists)
        app.staticTexts["Inbox"].tap()
        XCTAssertTrue(app.staticTexts["Pay rent"].waitForExistence(timeout: 3), "Today adds to Inbox")
    }

    private func shot(_ name: String) {
        guard let dir = ProcessInfo.processInfo.environment["SHOT_DIR"] else { return }
        let png = XCUIScreen.main.screenshot().pngRepresentation
        try? png.write(to: URL(fileURLWithPath: dir).appendingPathComponent("\(name).png"))
    }
}
