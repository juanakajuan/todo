import XCTest

/// Drives the real app against a real server. Run by hand: it needs the Rust server on the
/// address in `TEST_RUNNER_TODO_SERVER_URL`, seeded with a list named "Errands".
/// `TEST_RUNNER_SHOT_DIR` is where screenshots go.
final class EndToEndTests: XCTestCase {
    @MainActor
    func testPullsEditsAndPushes() throws {
        let env = ProcessInfo.processInfo.environment
        let server = try XCTUnwrap(env["TODO_SERVER_URL"], "set TEST_RUNNER_TODO_SERVER_URL")
        let shots = env["SHOT_DIR"]

        func shot(_ name: String) {
            guard let shots else { return }
            let png = XCUIScreen.main.screenshot().pngRepresentation
            try? png.write(to: URL(fileURLWithPath: shots).appendingPathComponent("\(name).png"))
        }

        let app = XCUIApplication()
        app.launchEnvironment["TODO_SERVER_URL"] = server
        app.launchEnvironment["TODO_IN_MEMORY"] = "1"
        app.launch()
        app.showLists()

        let errands = app.staticTexts["Errands"]
        XCTAssertTrue(errands.waitForExistence(timeout: 15), "list was not pulled from the server")
        sleep(1)
        shot("1-lists")

        errands.tap()
        XCTAssertTrue(app.staticTexts["Buy oat milk"].waitForExistence(timeout: 5))
        XCTAssertTrue(app.staticTexts["Today"].exists)
        XCTAssertTrue(app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'Overdue'")).firstMatch.exists)

        let quickAdd = app.textFields["quickAdd"]
        quickAdd.tap()
        quickAdd.typeText("Added in the app\n")
        quickAdd.typeText("Second quick add\n")
        XCTAssertTrue(app.staticTexts["Second quick add"].waitForExistence(timeout: 3))
        XCTAssertTrue(app.keyboards.count > 0, "submit should keep the keyboard up")
        shot("2-tasks-keyboard")
        app.navigationBars.firstMatch.tap()
        shot("2-tasks")

        app.staticTexts["Buy oat milk"].tap()
        XCTAssertTrue(app.textFields["editTitle"].waitForExistence(timeout: 3))
        shot("4-edit-sheet")
        app.buttons["Cancel"].tap()
        sleep(1)
        let cell = app.cells.element(boundBy: 0)
        cell.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.5)).press(
            forDuration: 0.1,
            thenDragTo: cell.coordinate(withNormalizedOffset: CGVector(dx: 0.55, dy: 0.5)),
            withVelocity: .slow, thenHoldForDuration: 1)
        shot("3-swipe-trailing")
        sleep(3)  // let the 1s debounce push the new tasks
    }

    @MainActor
    func testSettingsShowsServerField() throws {
        let app = XCUIApplication()
        app.launchEnvironment["TODO_IN_MEMORY"] = "1"
        app.launch()
        app.showLists()
        app.buttons["settings"].tap()
        XCTAssertTrue(app.textFields["serverURL"].waitForExistence(timeout: 3))
        if let shots = ProcessInfo.processInfo.environment["SHOT_DIR"] {
            let png = XCUIScreen.main.screenshot().pngRepresentation
            try? png.write(to: URL(fileURLWithPath: shots).appendingPathComponent("5-settings.png"))
        }
    }
}
