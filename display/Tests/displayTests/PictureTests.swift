import XCTest

@testable import display

final class PictureTests: XCTestCase {
    /// Rows longer than the picture, as macOS may give them; `colour` gives red, green and blue of a pixel
    func converted(_ colour: (Int, Int) -> (UInt8, UInt8, UInt8)) -> [UInt16] {
        let row = 4 * 640 + 64
        var bytes = [UInt8](repeating: 0x55, count: 480 * row)
        for y in 0..<480 {
            for x in 0..<640 {
                let (r, g, b) = colour(x, y)
                bytes.replaceSubrange(y * row + 4 * x..<y * row + 4 * x + 4, with: [b, g, r, 0xFF])
            }
        }
        let d = convert(bytes, bytesPerRow: row) as Data
        XCTAssertEqual(d.count, 153600)
        return stride(from: 0, to: d.count, by: 2).map { UInt16(d[$0]) | UInt16(d[$0 + 1]) << 8 }
    }
    func testColoursAndPlaces() {
        // Four fields: red, green, blue, white
        let p = converted { x, y in
            switch (x < 320, y < 240) {
            case (true, true): (255, 0, 0)
            case (false, true): (0, 255, 0)
            case (true, false): (0, 0, 255)
            case (false, false): (255, 255, 255)
            }
        }
        for y in 0..<240 {
            for x in 0..<320 {
                let wanted: UInt16 = y < 120 ? (x < 160 ? 0xF800 : 0x07E0) : (x < 160 ? 0x001F : 0xFFFF)
                XCTAssertEqual(p[x * 240 + 239 - y], wanted)
            }
        }
    }
    func testMeanOfFour() {
        // Fine lines and a chequered pattern become grey, one bright pixel of four a quarter
        for pattern in [{ x, _ in x % 2 }, { _, y in y % 2 }, { x, y in (x + y) % 2 }] as [(Int, Int) -> Int] {
            let p = converted { x, y in pattern(x, y) == 0 ? (0, 0, 0) : (255, 255, 255) }
            XCTAssertEqual(Set(p), [16 << 11 | 32 << 5 | 16])
        }
        XCTAssertEqual(Set(converted { x, y in x % 2 + y % 2 == 0 ? (255, 255, 255) : (0, 0, 0) }), [8 << 11 | 16 << 5 | 8])
    }
    func testNewestAlone() {
        let n = Newest()
        XCTAssertNil(n.next())
        let (a, b) = (NSMutableData(length: 1)!, NSMutableData(length: 2)!)
        n.put(a)
        n.put(b)
        XCTAssertEqual(n.next()?.length, 2)
        // Nothing new: the same again, after a while
        let start = Date()
        XCTAssertEqual(n.next()?.length, 2)
        XCTAssertGreaterThan(Date().timeIntervalSince(start), 0.2)
    }
}
