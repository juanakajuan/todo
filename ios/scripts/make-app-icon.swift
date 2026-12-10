import AppKit
import CoreGraphics

let size = 1024
let viewBox: CGFloat = 64
let scale = CGFloat(size) / viewBox
let accent = CGColor(red: 0x0a / 255, green: 0x84 / 255, blue: 0xff / 255, alpha: 1)
let background = CGColor(red: 0x16 / 255, green: 0x16 / 255, blue: 0x16 / 255, alpha: 1)
let out = "Todo/Assets.xcassets/AppIcon.appiconset"

/// Draws the ring and check in `glyph`, over `fill` (nil leaves the background transparent).
func render(_ name: String, fill: CGColor?, glyph: CGColor) {
    // App Store icons must be opaque: https://developer.apple.com/design/human-interface-guidelines/app-icons
    let alpha: CGImageAlphaInfo = fill == nil ? .premultipliedLast : .noneSkipLast
    let context = CGContext(
        data: nil, width: size, height: size, bitsPerComponent: 8, bytesPerRow: 0,
        space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: alpha.rawValue)!
    context.translateBy(x: 0, y: CGFloat(size))
    context.scaleBy(x: scale, y: -scale)
    if let fill {
        context.setFillColor(fill)
        context.fill(CGRect(x: 0, y: 0, width: viewBox, height: viewBox))
    }
    context.setStrokeColor(glyph)
    context.setLineWidth(5)
    context.setLineCap(.round)
    context.setLineJoin(.round)
    context.strokeEllipse(in: CGRect(x: 32 - 18, y: 32 - 18, width: 36, height: 36))
    context.move(to: CGPoint(x: 23.5, y: 32.5))
    context.addLine(to: CGPoint(x: 29.5, y: 38.5))
    context.addLine(to: CGPoint(x: 40.5, y: 26.5))
    context.strokePath()
    let rep = NSBitmapImageRep(cgImage: context.makeImage()!)
    try! rep.representation(using: .png, properties: [:])!
        .write(to: URL(fileURLWithPath: "\(out)/\(name)"))
}

render("icon.png", fill: background, glyph: accent)
render("icon-dark.png", fill: nil, glyph: accent)
render("icon-tinted.png", fill: nil, glyph: CGColor(gray: 1, alpha: 1))

let contents = """
{
  "images" : [
    { "filename" : "icon.png", "idiom" : "universal", "platform" : "ios", "size" : "1024x1024" },
    { "appearances" : [ { "appearance" : "luminosity", "value" : "dark" } ],
      "filename" : "icon-dark.png", "idiom" : "universal", "platform" : "ios", "size" : "1024x1024" },
    { "appearances" : [ { "appearance" : "luminosity", "value" : "tinted" } ],
      "filename" : "icon-tinted.png", "idiom" : "universal", "platform" : "ios", "size" : "1024x1024" }
  ],
  "info" : { "author" : "xcode", "version" : 1 }
}

"""
try! contents.write(toFile: "\(out)/Contents.json", atomically: true, encoding: .utf8)
