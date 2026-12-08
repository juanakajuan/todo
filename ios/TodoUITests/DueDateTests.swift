import XCTest

/// The Due sheet and the Edit sheet set a due date with the same picker. Needs no server.
final class DueDateTests: XCTestCase {
    private var app: XCUIApplication!

    @MainActor
    override func setUp() async throws {
        continueAfterFailure = false
        app = XCUIApplication()
        app.launchEnvironment["TODO_IN_MEMORY"] = "1"
        app.launch()
        app.showLists()
        addUIInterruptionMonitor(withDescription: "Notifications") { alert in
            let allow = alert.buttons["Allow"]
            guard allow.exists else { return false }
            allow.tap()
            return true
        }
        app.staticTexts["Inbox"].tap()
        let quickAdd = app.textFields["quickAdd"]
        XCTAssertTrue(quickAdd.waitForExistence(timeout: 5))
        quickAdd.tap()
        quickAdd.typeText("Water plants\n")
        app.navigationBars.firstMatch.tap()
    }

    @MainActor
    func testBothSheetsOfferTheSameChoices() throws {
        openDueSheet()
        let dueChoices = choices()
        app.buttons["Cancel"].tap()

        openEditSheet()
        XCTAssertEqual(choices(), dueChoices)
        XCTAssertEqual(dueChoices, ["Today": true, "Tomorrow": true, "Next Week": true, "dueCalendar": true])
    }

    @MainActor
    func testCalendarDayAppliesWithoutAConfirmButton() throws {
        openDueSheet()
        let calendar = app.datePickers["dueCalendar"]
        calendar.swipeUp()
        // Any day but today, which the calendar already shows as selected.
        let target = Calendar.current.component(.day, from: Date()) == 28 ? 27 : 28
        let day = calendar.buttons.matching(NSPredicate(format: "label ENDSWITH %@", " \(target)")).firstMatch
        XCTAssertTrue(day.waitForExistence(timeout: 3))
        day.tap()

        XCTAssertTrue(app.navigationBars["Due"].waitForNonExistence(timeout: 3), "the sheet closes on a pick")
        XCTAssertFalse(app.buttons["Set Date"].exists)
        app.tap()  // let the notification alert's monitor run
        let row = app.cells.containing(.staticText, identifier: "Water plants").firstMatch
        XCTAssertTrue(row.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "\(target)")).firstMatch.exists)
    }

    @MainActor
    func testEditSheetSetsAndClearsWithPresets() throws {
        let row = app.cells.containing(.staticText, identifier: "Water plants").firstMatch

        openEditSheet()
        XCTAssertFalse(app.buttons["No Due Date"].exists, "nothing to clear yet")
        app.buttons["Tomorrow"].tap()
        XCTAssertTrue(app.buttons["Tomorrow"].isSelected)
        app.buttons["Save"].tap()
        app.tap()
        XCTAssertTrue(row.staticTexts["Tomorrow"].waitForExistence(timeout: 3))

        openEditSheet()
        app.buttons["No Due Date"].tap()
        app.buttons["Save"].tap()
        XCTAssertTrue(row.staticTexts["Tomorrow"].waitForNonExistence(timeout: 3))
    }

    @MainActor
    private func openDueSheet() {
        let row = app.cells.containing(.staticText, identifier: "Water plants").firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 3))
        row.swipeLeft()
        app.buttons["Due"].tap()
        XCTAssertTrue(app.navigationBars["Due"].waitForExistence(timeout: 3))
    }

    @MainActor
    private func openEditSheet() {
        app.staticTexts["Water plants"].tap()
        XCTAssertTrue(app.navigationBars["Edit Task"].waitForExistence(timeout: 3))
    }

    /// Which due-date controls the open sheet shows.
    @MainActor
    private func choices() -> [String: Bool] {
        var found: [String: Bool] = [:]
        for name in ["Today", "Tomorrow", "Next Week"] {
            found[name] = app.buttons[name].waitForExistence(timeout: 3)
        }
        found["dueCalendar"] = app.datePickers["dueCalendar"].exists
        return found
    }
}
