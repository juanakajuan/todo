import XCTest

/// The engine behind `ios/.claude/skills/verify`: a long-running UI test that launches the app and
/// then executes commands that `verify-ios.sh` drops into `TEST_RUNNER_DRIVE_DIR`, one at a time.
/// Each command is real XCUITest input (taps, typing, swipes), so it goes through the same
/// accessibility and event path a user's finger does. Skipped unless the drive dir is set, so a
/// plain run of the `TodoUITests` scheme is unaffected.
///
/// Protocol: the script writes `cmd` (a verb and tab-separated arguments); the driver deletes it,
/// runs it, and writes `out` (first line `ok` or `err`, then the body).
final class DriverTests: XCTestCase {
    @MainActor private var app: XCUIApplication!
    @MainActor private var springboard: XCUIApplication!

    @MainActor
    func testDrive() throws {
        let env = ProcessInfo.processInfo.environment
        guard let dirPath = env["DRIVE_DIR"] else { throw XCTSkip("set TEST_RUNNER_DRIVE_DIR") }
        let dir = URL(fileURLWithPath: dirPath)
        let cmdURL = dir.appendingPathComponent("cmd")
        continueAfterFailure = true
        executionTimeAllowance = 24 * 3600
        app = XCUIApplication()
        springboard = XCUIApplication(bundleIdentifier: "com.apple.springboard")

        // Always set: empty keeps the app local-only even if a server URL was saved in Settings.
        app.launchEnvironment["TODO_SERVER_URL"] = env["TODO_SERVER_URL"] ?? ""
        app.launch()
        write(dir, "ready", "launched \(app.state.rawValue)\nTODO_SERVER_URL=\(app.launchEnvironment["TODO_SERVER_URL"] ?? "")")

        var idle = Date()
        while Date().timeIntervalSince(idle) < 4 * 3600 {
            guard let raw = try? String(contentsOf: cmdURL, encoding: .utf8) else {
                Thread.sleep(forTimeInterval: 0.1)
                continue
            }
            try? FileManager.default.removeItem(at: cmdURL)
            idle = Date()
            let parts = raw.trimmingCharacters(in: .newlines).components(separatedBy: "\t")
            if parts.first == "quit" {
                write(dir, "out", "ok\nbye")
                return
            }
            issues = []
            var result: String
            do {
                result = "ok\n" + (try run(parts))
            } catch {
                result = "err\n\(error)"
            }
            if !issues.isEmpty { result = "err\n" + issues.joined(separator: "\n") }
            write(dir, "out", result)
        }
    }

    /// XCUITest failures (an element that vanished mid-action, say) become the command's `err`
    /// answer instead of ending the session.
    nonisolated(unsafe) private var issues: [String] = []

    override func record(_ issue: XCTIssue) {
        issues.append(issue.compactDescription)
    }

    struct Failure: Error, CustomStringConvertible {
        var description: String
    }

    @MainActor
    private func run(_ parts: [String]) throws -> String {
        let verb = parts[0]
        let args = Array(parts.dropFirst())
        func arg(_ i: Int) throws -> String {
            guard i < args.count else { throw Failure(description: "\(verb): missing argument \(i + 1)") }
            return args[i]
        }
        switch verb {
        case "ping":
            return "state=\(app.state.rawValue) TODO_SERVER_URL=\(app.launchEnvironment["TODO_SERVER_URL"] ?? "")"
        case "tree":
            return app.debugDescription
        case "sbtree":
            return springboard.debugDescription
        case "banners":
            // Notification banners on screen now, newest first; empty when none.
            let banners = springboard.descendants(matching: .any)
                .matching(identifier: "NotificationShortLookView").allElementsBoundByIndex
            return banners.map(\.label).joined(separator: "\n")
        case "tap":
            let el = try find(arg(0), timeout: 5)
            let what = describe(el)
            el.tap()
            return "tapped \(what)"
        case "longpress":
            let el = try find(arg(0), timeout: 5)
            let what = describe(el)
            el.press(forDuration: Double(args.count > 1 ? args[1] : "1.5") ?? 1.5)
            return "long-pressed \(what)"
        case "type":
            let el = try find(arg(0), timeout: 5)
            if !focused(el) { el.tap() }
            let text = try arg(1).replacingOccurrences(of: "\\n", with: "\n")
            let what = describe(el)
            el.typeText(text)
            return "typed \(text.debugDescription) into \(what)"
        case "clear":
            let el = try find(arg(0), timeout: 5)
            if !focused(el) { el.tap() }
            let current = (el.value as? String) ?? ""
            el.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: current.count))
            return "cleared \(current.count) characters"
        case "reveal":
            // Opens a row's swipe actions without a full swipe (a full trailing swipe deletes).
            let el = try find(arg(0), timeout: 5)
            let what = describe(el)
            let trailing = (args.count < 2 || args[1] == "trailing")
            let from = el.coordinate(withNormalizedOffset: CGVector(dx: trailing ? 0.9 : 0.1, dy: 0.5))
            let to = el.coordinate(withNormalizedOffset: CGVector(dx: trailing ? 0.55 : 0.45, dy: 0.5))
            from.press(forDuration: 0.1, thenDragTo: to, withVelocity: .slow, thenHoldForDuration: 0.5)
            return "revealed \(trailing ? "trailing" : "leading") actions on \(what)"
        case "swipe":
            let el = try find(arg(0), timeout: 5)
            let what = describe(el)
            switch try arg(1) {
            case "left": el.swipeLeft()
            case "right": el.swipeRight()
            case "up": el.swipeUp()
            case "down": el.swipeDown()
            default: throw Failure(description: "swipe direction is left, right, up or down")
            }
            return "swiped \(args[1]) on \(what)"
        case "wait":
            let timeout = Double(args.count > 1 ? args[1] : "10") ?? 10
            let el = try find(arg(0), timeout: timeout)
            return "found \(describe(el))"
        case "gone":
            let el = query(try arg(0))
            let timeout = Double(args.count > 1 ? args[1] : "10") ?? 10
            let deadline = Date().addingTimeInterval(timeout)
            while el.exists && Date() < deadline { Thread.sleep(forTimeInterval: 0.2) }
            if el.exists { throw Failure(description: "still there after \(timeout)s: \(args[0])") }
            return "gone: \(args[0])"
        case "exists":
            return query(try arg(0)).exists ? "yes" : "no"
        case "read":
            let el = try find(arg(0), timeout: 5)
            return "label=\(el.label.debugDescription) value=\(String(describing: el.value))"
        case "home":
            XCUIDevice.shared.press(.home)
            return "pressed home; app state=\(app.state.rawValue)"
        case "activate":
            app.activate()
            return "activated; app state=\(app.state.rawValue)"
        case "relaunch":
            app.terminate()
            app.launch()
            return "relaunched; app state=\(app.state.rawValue)"
        default:
            throw Failure(description: "unknown command \(verb)")
        }
    }

    /// `KIND:VALUE`, chained with ` > ` to search inside the previous match.
    /// Kinds: id, label, button, field, text, cell (a title or an index), nav (navigation bar
    /// button), switch (the knob of the Toggle with that identifier; tapping the row's label does
    /// not flip it), sb (any springboard element by label or identifier: alerts, home screen,
    /// widgets). A bare value means `label:`.
    @MainActor
    private func query(_ spec: String) -> XCUIElement {
        var scope: XCUIElement = app
        for step in spec.components(separatedBy: " > ") {
            let (kind, value): (String, String) = {
                guard let colon = step.firstIndex(of: ":") else { return ("label", step) }
                return (String(step[..<colon]), String(step[step.index(after: colon)...]))
            }()
            let any = scope.descendants(matching: .any)
            switch kind {
            case "id": scope = any.matching(identifier: value).firstMatch
            case "button": scope = scope.buttons[value].firstMatch
            case "field": scope = scope.textFields[value].firstMatch
            case "text": scope = scope.staticTexts[value].firstMatch
            case "nav": scope = app.navigationBars.buttons[value].firstMatch
            case "switch": scope = any.matching(identifier: value).firstMatch.switches.firstMatch
            case "sb":
                scope = springboard.descendants(matching: .any).matching(
                    NSPredicate(format: "label == %@ OR identifier == %@", value, value)
                ).firstMatch
            case "cell":
                if let index = Int(value) {
                    scope = scope.cells.element(boundBy: index)
                } else {
                    scope = scope.cells.containing(.staticText, identifier: value).firstMatch
                }
            default: scope = any.matching(NSPredicate(format: "label == %@", value)).firstMatch
            }
        }
        return scope
    }

    @MainActor
    private func find(_ spec: String, timeout: TimeInterval) throws -> XCUIElement {
        let el = query(spec)
        guard el.waitForExistence(timeout: timeout) else {
            throw Failure(description: "not found after \(timeout)s: \(spec)")
        }
        return el
    }

    /// XCUIElement exposes keyboard focus only through KVC.
    private func focused(_ el: XCUIElement) -> Bool {
        (el.value(forKey: "hasKeyboardFocus") as? Bool) ?? false
    }

    private func describe(_ el: XCUIElement) -> String {
        "\(el.elementType.rawValue) label=\(el.label.debugDescription) id=\(el.identifier.debugDescription)"
    }

    private func write(_ dir: URL, _ name: String, _ text: String) {
        let tmp = dir.appendingPathComponent(name + ".tmp")
        let target = dir.appendingPathComponent(name)
        try? text.write(to: tmp, atomically: false, encoding: .utf8)
        // rename(2) is atomic, so the script never reads a half-written file.
        _ = rename(tmp.path, target.path)
    }
}
