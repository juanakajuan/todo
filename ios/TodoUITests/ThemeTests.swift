import XCTest

/// Checks sheet rows against the theme's colours by sampling screenshot pixels. Needs no server.
final class ThemeTests: XCTestCase {
    /// `Theme.surface` in `Shared/Theme.swift`.
    private let surface: (r: Int, g: Int, b: Int) = (0x1F, 0x1F, 0x1F)

    @MainActor
    func testDueSheetRowsUseSurface() throws {
        let app = XCUIApplication()
        app.launchEnvironment["TODO_IN_MEMORY"] = "1"
        app.launch()
        app.showLists()

        app.staticTexts["Inbox"].tap()
        let quickAdd = app.textFields["quickAdd"]
        XCTAssertTrue(quickAdd.waitForExistence(timeout: 5))
        quickAdd.tap()
        quickAdd.typeText("Theme check\n")
        app.navigationBars.firstMatch.tap()

        let cell = app.cells.containing(.staticText, identifier: "Theme check").firstMatch
        XCTAssertTrue(cell.waitForExistence(timeout: 3))
        cell.swipeLeft()
        app.buttons["Due"].tap()

        let today = app.cells.containing(.button, identifier: "Today").firstMatch
        XCTAssertTrue(today.waitForExistence(timeout: 3))
        sleep(1)  // let the sheet finish presenting

        let frame = today.frame
        let point = CGPoint(x: frame.maxX - 12, y: frame.midY)
        let pixel = try XCTUnwrap(rgb(of: XCUIScreen.main.screenshot().image, at: point))
        XCTAssertLessThanOrEqual(abs(pixel.r - surface.r), 2, "row colour \(pixel)")
        XCTAssertLessThanOrEqual(abs(pixel.g - surface.g), 2, "row colour \(pixel)")
        XCTAssertLessThanOrEqual(abs(pixel.b - surface.b), 2, "row colour \(pixel)")
    }

    /// The sRGB colour of `image` at `point`, in points.
    private func rgb(of image: UIImage, at point: CGPoint) -> (r: Int, g: Int, b: Int)? {
        guard let cg = image.cgImage else { return nil }
        let x = Int(point.x * image.scale)
        let y = Int(point.y * image.scale)
        guard let crop = cg.cropping(to: CGRect(x: x, y: y, width: 1, height: 1)) else { return nil }
        var bytes = [UInt8](repeating: 0, count: 4)
        let drawn = bytes.withUnsafeMutableBytes { buffer -> Bool in
            guard
                let context = CGContext(
                    data: buffer.baseAddress, width: 1, height: 1, bitsPerComponent: 8,
                    bytesPerRow: 4, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)
            else { return false }
            context.draw(crop, in: CGRect(x: 0, y: 0, width: 1, height: 1))
            return true
        }
        return drawn ? (Int(bytes[0]), Int(bytes[1]), Int(bytes[2])) : nil
    }
}
