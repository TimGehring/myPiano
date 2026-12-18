import CoreGraphics
import ImageIO
import Foundation
// colors PNG: Größe, Anzahl grober Farben, Anteil der häufigsten Farbe
let url = URL(fileURLWithPath: CommandLine.arguments[1]) as CFURL
guard let src = CGImageSourceCreateWithURL(url, nil), let img = CGImageSourceCreateImageAtIndex(src, 0, nil) else { print("noimage"); exit(0) }
let w = img.width / 4, h = img.height / 4
var px = [UInt8](repeating: 0, count: w * h * 4)
let ctx = CGContext(data: &px, width: w, height: h, bitsPerComponent: 8, bytesPerRow: w * 4, space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
ctx.draw(img, in: CGRect(x: 0, y: 0, width: w, height: h))
var counts: [UInt32: Int] = [:]
for i in stride(from: 0, to: px.count, by: 4) {
    let k = UInt32(px[i] >> 3) << 10 | UInt32(px[i+1] >> 3) << 5 | UInt32(px[i+2] >> 3)
    counts[k, default: 0] += 1
}
let top = counts.max { $0.value < $1.value }!
print("size=\(img.width)x\(img.height) colors=\(counts.count) top=\(String(top.key, radix: 16)) \(100 * top.value / (w * h))%")
