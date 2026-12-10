import XCTest

/// The New List alert and the Edit List sheet refuse a blank name. Needs no server.
final class ListNameTests: XCTestCase {
    @MainActor
    func testBlankNameCannotBeSubmitted() {
        let shots = ProcessInfo.processInfo.environment["SHOT_DIR"]
        func shot(_ name: String) {
            guard let shots else { return }
            let png = XCUIScreen.main.screenshot().pngRepresentation
            try? png.write(to: URL(fileURLWithPath: shots).appendingPathComponent("\(name).png"))
        }

        let app = XCUIApplication()
        app.launchEnvironment["TODO_IN_MEMORY"] = "1"
        app.launch()
        app.showLists()

        app.buttons["addList"].tap()
        let newList = app.alerts["New List"]
        XCTAssertTrue(newList.waitForExistence(timeout: 5))
        let create = newList.buttons["Create"]
        XCTAssertFalse(create.isEnabled, "Create with an empty name")
        newList.textFields.firstMatch.typeText("   ")
        XCTAssertFalse(create.isEnabled, "Create with a blank name")
        create.tap()
        shot("new-list-blank-tapped")
        XCTAssertTrue(newList.exists, "a blank Create closed the alert")
        newList.textFields.firstMatch.typeText("Home")
        XCTAssertTrue(create.isEnabled)
        create.tap()

        let row = app.staticTexts["Home"]
        XCTAssertTrue(row.waitForExistence(timeout: 3))
        row.press(forDuration: 1)
        app.buttons["Edit"].tap()
        let sheet = app.navigationBars["Edit List"]
        XCTAssertTrue(sheet.waitForExistence(timeout: 3))
        let field = app.textFields["listName"]
        field.tap()
        field.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: "Home".count) + " ")
        XCTAssertFalse(sheet.buttons["Save"].isEnabled, "Save with a blank name")
        field.typeText("Errands")
        let emoji = app.textFields["listEmoji"]
        emoji.tap()
        emoji.typeText("a")
        XCTAssertEqual(emoji.value as? String, "Emoji", "the emoji field refuses a letter")
        emoji.typeText("🧺🏠")
        XCTAssertEqual(emoji.value as? String, "🧺", "the emoji field keeps one character")
        app.buttons["Green"].tap()
        shot("edit-list-sheet")
        sheet.buttons["Save"].tap()
        XCTAssertTrue(app.staticTexts["🧺 Errands"].waitForExistence(timeout: 3))
    }
}
