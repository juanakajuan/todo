import XCTest

/// The app opens on Today; a task added there is due today and lives in Inbox. Needs no server.
final class TodayViewTests: XCTestCase {
    @MainActor
    func testOpensOnTodayAndAddsDueTodayTasks() throws {
        let app = XCUIApplication()
        app.launchEnvironment["TODO_IN_MEMORY"] = "1"
        app.launch()

        XCTAssertTrue(app.navigationBars["Today"].waitForExistence(timeout: 5))
        XCTAssertEqual(app.staticTexts["todaySummary"].label, "✓ 0 tasks")

        let quickAdd = app.textFields["quickAdd"]
        quickAdd.tap()
        quickAdd.typeText("Pay rent\n")
        XCTAssertTrue(app.staticTexts["Pay rent"].waitForExistence(timeout: 3))
        XCTAssertEqual(app.staticTexts["todaySummary"].label, "✓ 1 task")
        quickAdd.typeText("Call the dentist\n")
        XCTAssertEqual(app.staticTexts["todaySummary"].label, "✓ 2 tasks")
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
