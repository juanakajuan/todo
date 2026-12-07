// Usage: swift render-icon.swift <in.svg> <out.png> <size>
// Draws the artwork inset on a transparent canvas, the way macOS app icons are laid out.
import AppKit

let args = CommandLine.arguments
guard args.count == 4, let side = Int(args[3]), let image = NSImage(contentsOfFile: args[1]) else {
    FileHandle.standardError.write(Data("usage: render-icon.swift in.svg out.png size\n".utf8))
    exit(2)
}

guard let rep = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: side, pixelsHigh: side, bitsPerSample: 8,
    samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
    bytesPerRow: 0, bitsPerPixel: 0
) else { exit(1) }

let content = CGFloat(side) * 824 / 1024
let inset = (CGFloat(side) - content) / 2
NSGraphicsContext.saveGraphicsState()
NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
NSGraphicsContext.current?.imageInterpolation = .high
image.draw(in: NSRect(x: inset, y: inset, width: content, height: content))
NSGraphicsContext.restoreGraphicsState()

guard let png = rep.representation(using: .png, properties: [:]) else { exit(1) }
try png.write(to: URL(fileURLWithPath: args[2]))
