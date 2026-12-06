import AppKit
import Foundation
import UniformTypeIdentifiers

enum IconReadError: Error {
    case unreadableIcon
    case noBitmap
    case unexpectedIcon(String, Int)
}

func rasterize(_ image: NSImage, size: Int) throws -> NSBitmapImageRep {
    guard let bitmap = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
        colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
    ), let context = NSGraphicsContext(bitmapImageRep: bitmap) else {
        throw IconReadError.noBitmap
    }
    bitmap.bitmapData?.initialize(repeating: 0, count: bitmap.bytesPerPlane)
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = context
    image.draw(
        in: CGRect(x: 0, y: 0, width: size, height: size),
        from: .zero, operation: .copy, fraction: 1
    )
    NSGraphicsContext.restoreGraphicsState()
    return bitmap
}

func meanDifference(_ a: NSBitmapImageRep, _ b: NSBitmapImageRep) -> Double {
    let size = a.pixelsWide
    var difference = 0.0
    for y in 0..<size {
        for x in 0..<size {
            let left = a.colorAt(x: x, y: y)!.usingColorSpace(.deviceRGB)!
            let right = b.colorAt(x: x, y: y)!.usingColorSpace(.deviceRGB)!
            let leftBackground = (1 - left.alphaComponent) * 0.82
            let rightBackground = (1 - right.alphaComponent) * 0.82
            let leftRGB = [left.redComponent, left.greenComponent, left.blueComponent]
            let rightRGB = [right.redComponent, right.greenComponent, right.blueComponent]
            for channel in 0..<3 {
                let leftValue = leftRGB[channel] * left.alphaComponent + leftBackground
                let rightValue = rightRGB[channel] * right.alphaComponent + rightBackground
                difference += abs(leftValue - rightValue)
            }
        }
    }
    return 255 * difference / Double(size * size * 3)
}

let mounted = CommandLine.arguments[1]
let copied = CommandLine.arguments[2]
let output = URL(fileURLWithPath: CommandLine.arguments[3], isDirectory: true)
guard let embedded = NSImage(contentsOfFile: mounted + "/Contents/Resources/Chaft.icns") else {
    throw IconReadError.unreadableIcon
}

let images = [
    ("embedded", embedded),
    ("mounted", NSWorkspace.shared.icon(forFile: mounted)),
    ("copied", NSWorkspace.shared.icon(forFile: copied)),
    ("generic", NSWorkspace.shared.icon(for: .applicationBundle)),
]
var unexpected: [(String, Int)] = []
for size in [16, 32, 64, 128, 256] {
    let bitmaps = try images.map { try rasterize($0.1, size: size) }
    for (image, bitmap) in zip(images, bitmaps) {
        guard let png = bitmap.representation(using: .png, properties: [:]) else {
            throw IconReadError.noBitmap
        }
        let url = output.appendingPathComponent("\(image.0)-\(size).png")
        try png.write(to: url)
    }
    for index in [1, 2] {
        let assetDifference = meanDifference(bitmaps[index], bitmaps[0])
        let genericDifference = meanDifference(bitmaps[index], bitmaps[3])
        let name = images[index].0
        print("\(name) \(size) px: embedded \(assetDifference), generic \(genericDifference)")
        // Modern macOS redraws small icons. Compare full-size art quantitatively.
        if size >= 64 && assetDifference * 2 >= genericDifference {
            unexpected.append((name, size))
        }
    }
}
if let (name, size) = unexpected.first {
    throw IconReadError.unexpectedIcon(name, size)
}
