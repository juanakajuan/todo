import XCTest

/// The New List and Rename List alerts refuse a blank name. Needs no server.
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
        app.buttons["Rename"].tap()
        let rename = app.alerts["Rename List"]
        XCTAssertTrue(rename.waitForExistence(timeout: 3))
        let field = rename.textFields.firstMatch
        field.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: "Home".count) + " ")
        XCTAssertFalse(rename.buttons["Rename"].isEnabled, "Rename with a blank name")
        rename.buttons["Rename"].tap()
        shot("rename-blank-tapped")
        XCTAssertTrue(rename.exists, "a blank Rename closed the alert")
        field.typeText("Errands")
        XCTAssertTrue(rename.buttons["Rename"].isEnabled)
        rename.buttons["Rename"].tap()
        XCTAssertTrue(app.staticTexts["Errands"].waitForExistence(timeout: 3))
    }
}
