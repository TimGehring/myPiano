import CoreGraphics
import Foundation
// winid PID: CGWindowID des größten Layer-0-Fensters des Prozesses (Liste aller Fenster auf stderr).
let pid = Int32(CommandLine.arguments[1])!
let list = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as! [[String: Any]]
var best: (Int, Double) = (0, -1)
for w in list where (w[kCGWindowOwnerPID as String] as? Int32) == pid {
    let id = w[kCGWindowNumber as String] as? Int ?? 0
    let layer = w[kCGWindowLayer as String] as? Int ?? -1
    let b = w[kCGWindowBounds as String] as? [String: Double] ?? [:]
    let onscreen = w[kCGWindowIsOnscreen as String] as? Bool ?? false
    FileHandle.standardError.write("id=\(id) layer=\(layer) on=\(onscreen) \(b)\n".data(using: .utf8)!)
    let area = (b["Width"] ?? 0) * (b["Height"] ?? 0)
    if layer == 0 && area > best.1 { best = (id, area) }
}
print(best.0)
