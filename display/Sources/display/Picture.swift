import CoreVideo
import Foundation

/// The projector's panel, as it is held
let panel = (width: 320, height: 240)
/// The capture has twice as many pixels each way: one pixel of the panel is the mean of four
let display = (width: 2 * panel.width, height: 2 * panel.height)

/// Halves a picture of the display, turns it a quarter as the panel is mounted, and makes it RGB565, low byte first: the
/// pixel (x, y) goes to x * 240 + 239 - y. `from` has 4 bytes for each pixel: blue, green, red, and one not used.
func convert(_ from: UnsafeRawPointer, bytesPerRow: Int) -> NSMutableData {
    let picture = NSMutableData(length: 2 * panel.width * panel.height)!
    let to = picture.mutableBytes.assumingMemoryBound(to: UInt16.self)
    for y in 0..<panel.height {
        let upper = from.advanced(by: 2 * y * bytesPerRow).assumingMemoryBound(to: UInt8.self)
        let lower = upper.advanced(by: bytesPerRow)
        for x in 0..<panel.width {
            func sum(_ colour: Int) -> UInt32 {
                let at = 8 * x + colour
                return UInt32(upper[at]) + UInt32(upper[at + 4]) + UInt32(lower[at]) + UInt32(lower[at + 4])
            }
            // From 0...1020 to 0...31 or 0...63, to the nearest
            let (blue, green, red) = ((sum(0) * 31 + 510) / 1020, (sum(1) * 63 + 510) / 1020, (sum(2) * 31 + 510) / 1020)
            to[x * panel.height + panel.height - 1 - y] = UInt16(red << 11 | green << 5 | blue).littleEndian
        }
    }
    return picture
}

func convert(_ buffer: CVPixelBuffer) -> NSMutableData? {
    guard CVPixelBufferGetWidth(buffer) == display.width, CVPixelBufferGetHeight(buffer) == display.height,
        CVPixelBufferLockBaseAddress(buffer, .readOnly) == kCVReturnSuccess
    else { return nil }
    defer { CVPixelBufferUnlockBaseAddress(buffer, .readOnly) }
    guard let base = CVPixelBufferGetBaseAddress(buffer) else { return nil }
    return convert(base, bytesPerRow: CVPixelBufferGetBytesPerRow(buffer))
}

/// Holds one picture, the newest: what the camera has no time for is dropped.
final class Newest {
    private let condition = NSCondition()
    private var picture: NSMutableData?
    private var new = false

    func put(_ p: NSMutableData) {
        condition.lock()
        (picture, new) = (p, true)
        condition.signal()
        condition.unlock()
    }
    /// Waits for a new picture. If none comes for a while, gives the last one again: the camera switches its lamp off when
    /// the computer is silent. Nil if there never was one.
    func next() -> NSMutableData? {
        condition.lock()
        defer { condition.unlock() }
        let limit = Date(timeIntervalSinceNow: 0.25)
        while !new && condition.wait(until: limit) {}
        new = false
        return picture
    }
}
