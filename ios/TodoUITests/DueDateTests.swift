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
        let quickAdd = app.openAddTask()
        quickAdd.typeText("Water plants\n")
        app.buttons["doneAdding"].tap()
    }

    @MainActor
    func testBothSheetsOfferTheSameChoices() throws {
        openDueSheet()
        let dueChoices = choices()
        app.buttons["Done"].tap()

        openEditSheet()
        XCTAssertEqual(choices(), dueChoices)
        XCTAssertEqual(dueChoices, ["Today": true, "Tomorrow": true, "Next Week": true, "dueCalendar": true])
    }

    @MainActor
    func testCalendarDayAppliesWithoutAConfirmButton() throws {
        openDueSheet()
        let calendar = app.datePickers["dueCalendar"]
        calendar.swipeUp()
        let target = Calendar.current.component(.day, from: Date()) == 28 ? 27 : 28
        let day = calendar.buttons.matching(NSPredicate(format: "label ENDSWITH %@", " \(target)")).firstMatch
        XCTAssertTrue(day.waitForExistence(timeout: 3))
        day.tap()

        XCTAssertTrue(app.navigationBars["Due"].waitForNonExistence(timeout: 3), "the sheet closes on a pick")
        XCTAssertFalse(app.buttons["Set Date"].exists)
        app.tap()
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
    func testTimeTurnsOnInTheDueSheetAndStaysOpen() throws {
        let row = app.cells.containing(.staticText, identifier: "Water plants").firstMatch
        openDueSheet()
        XCTAssertFalse(app.switches["dueTimeToggle"].exists, "no time without a date")
        app.buttons["Today"].tap()
        XCTAssertTrue(app.navigationBars["Due"].waitForNonExistence(timeout: 3))
        app.tap()
        XCTAssertTrue(row.staticTexts["Today"].waitForExistence(timeout: 3))

        openDueSheet()
        let toggle = app.switches["dueTimeToggle"]
        XCTAssertTrue(toggle.waitForExistence(timeout: 3))
        toggle.switches.firstMatch.tap()
        XCTAssertTrue(app.datePickers["dueTime"].waitForExistence(timeout: 3))
        XCTAssertTrue(app.navigationBars["Due"].exists, "changing the time keeps the sheet open")
        app.buttons["Done"].tap()

        let timed = NSPredicate(format: "label CONTAINS 'AM' OR label CONTAINS 'PM'")
        XCTAssertTrue(row.staticTexts.matching(timed).firstMatch.waitForExistence(timeout: 3))
        XCTAssertFalse(row.staticTexts["Today"].exists)

        openDueSheet()
        app.switches["dueTimeToggle"].switches.firstMatch.tap()
        app.buttons["Done"].tap()
        XCTAssertTrue(row.staticTexts["Today"].waitForExistence(timeout: 3))
    }

    @MainActor
    func testKeyboardDoesNotCoverRepeatMenuAfterQuickAdd() throws {
        let row = app.cells.containing(.staticText, identifier: "Water plants").firstMatch
        openDueSheet()
        app.buttons["Today"].tap()
        XCTAssertTrue(app.navigationBars["Due"].waitForNonExistence(timeout: 3))
        app.tap()
        XCTAssertTrue(row.staticTexts["Today"].waitForExistence(timeout: 3))

        let firstAdd = app.openAddTask()
        firstAdd.typeText("Buy milk\n")
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 3), "quick-add should keep the keyboard up")

        openDueSheet()
        let dueRepeat = app.buttons["dueRepeat"]
        XCTAssertTrue(dueRepeat.waitForExistence(timeout: 3))
        dueRepeat.tap()
        XCTAssertTrue(app.buttons["Daily"].waitForExistence(timeout: 3), "Repeat menu choices should appear")
        XCTAssertFalse(app.keyboards.firstMatch.exists, "keyboard should not cover the Due sheet's Repeat menu")
        app.buttons["Daily"].tap()
        app.buttons["Done"].tap()
        XCTAssertTrue(app.navigationBars["Due"].waitForNonExistence(timeout: 3))

        let secondAdd = app.openAddTask()
        secondAdd.typeText("Call mom\n")
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 3), "quick-add should keep the keyboard up")

        openEditSheet()
        let editRepeat = app.buttons["dueRepeat"]
        XCTAssertTrue(editRepeat.waitForExistence(timeout: 3))
        editRepeat.tap()
        XCTAssertTrue(app.buttons["Daily"].waitForExistence(timeout: 3), "Repeat menu choices should appear")
        XCTAssertFalse(app.keyboards.firstMatch.exists, "keyboard should not cover the Edit Task sheet's Repeat menu")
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
