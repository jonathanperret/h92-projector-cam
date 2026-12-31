import XCTest

@testable import display

final class SoundTests: XCTestCase {
    func testUnits() {
        let samples = Data((0..<1000).map { UInt8(truncatingIfNeeded: $0 * 7) })
        let d = Unit.sound(samples) as Data
        XCTAssertEqual(d.count, 3 * 512)
        XCTAssertEqual(Array(d[512..<528]), Array("H92 unit".utf8) + [1, 0, 0, 0, 240, 0, 0, 0])
        XCTAssertEqual(d[528..<1008], samples[480..<960])
        XCTAssertEqual(Array(d[1032..<1040]), [1, 0, 0, 0, 20, 0, 0, 0])
        XCTAssertEqual(d[1040..<1080], samples[960..<1000])
        XCTAssertEqual(Set(d[1080...]), [0])
        let p = Unit.picture(NSMutableData(data: Data([5, 6]))) as Data
        XCTAssertEqual(Array(p[..<16]), Array("H92 unit".utf8) + [0, 0, 0, 0, 0, 0, 0, 0])
        XCTAssertEqual(Array(p[512...]), [5, 6])
    }
    /// A socket in the place of the plug-in
    func testPartsAndEnd() throws {
        let s = socket(AF_INET, SOCK_STREAM, 0)
        var here = sockaddr_in()
        here.sin_family = sa_family_t(AF_INET)
        here.sin_addr.s_addr = INADDR_LOOPBACK.bigEndian
        var size = socklen_t(MemoryLayout<sockaddr_in>.size)
        let bound = withUnsafeMutablePointer(to: &here) {
            $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                Darwin.bind(s, $0, size) == 0 && listen(s, 1) == 0 && getsockname(s, $0, &size) == 0
            }
        }
        XCTAssert(bound)
        let came = expectation(description: "three parts")
        came.expectedFulfillmentCount = 3
        var got = Data()
        let sound = Sound(port: UInt16(bigEndian: here.sin_port)) {
            XCTAssertEqual($0.count, 1920)
            got.append($0)
            came.fulfill()
        }
        let device = accept(s, nil, nil)
        let sent = Data((0..<3 * 1920).map { UInt8(truncatingIfNeeded: $0 * 7) })
        // In pieces that do not fit the parts
        for from in stride(from: 0, to: sent.count, by: 1000) {
            let piece = sent[from..<min(from + 1000, sent.count)]
            XCTAssertEqual(piece.withUnsafeBytes { send(device, $0.baseAddress, piece.count, 0) }, piece.count)
        }
        wait(for: [came], timeout: 2)
        XCTAssertEqual(got, sent)
        // The end of the camera is that of the connection
        sound.stop()
        var byte: UInt8 = 0
        XCTAssertEqual(recv(device, &byte, 1, 0), 0)
        close(device)
        close(s)
    }
}
